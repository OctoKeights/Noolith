//! The talk window. The port of `Converter/NoolithData/src/Ui/UiTalk.cpp`
//! (OpenXRay xrGame/ui/UITalkWnd and UITalkDialogWnd, and talk.xml): what was
//! said so far above, the phrases the player can say below (clicked, or picked
//! with 1..9 and 0), a trade button and an exit.
//!
//! The C++ talk keeps pointers to its dialog library and host, so its window
//! calls `talk->Update()` and `talk->Ask(id)` bare. The Rust
//! [`crate::game::dialog::Talk`] is handed both each time, so the window is
//! given a [`TalkSession`] instead: the talk together with what it runs on, by
//! whoever owns them.

use crate::cpp::max_f32;
use crate::game::dialog::{Answer, Question};
use crate::ui::controls::*;
use crate::ui::core::{Rect, with_ui};
use crate::ui::dialog::*;
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `DIK_ESCAPE`.
const DIK_ESCAPE: i32 = 1;
/// `DIK_1` ... `DIK_0` = 11.
const DIK_1: i32 = 2;

/// A talk the window shows and drives: `game::Talk`, with its library and host.
pub trait TalkSession {
    fn active(&self) -> bool;
    /// `Talk::update`.
    fn update(&self);
    /// `Talk::ask`: the player says the question of this id.
    fn ask(&self, question_id: &str);
    fn answers(&self) -> Vec<Answer>;
    fn questions(&self) -> Vec<Question>;
}

pub type TalkRef = Rc<dyn TalkSession>;

fn talk_translate(id: &str) -> String {
    with_ui(|ui| ui.strings.translate(id)).unwrap_or_else(|| id.to_string())
}

fn talk_attribute(xml: &XmlReader, path: &str, name: &str, fallback: f32) -> f32 {
    match xml.navigate_to_node(path, 0) {
        Some(node) => xml.read_attrib_flt_of(Some(node), name, fallback),
        None => fallback,
    }
}

struct ShownQuestion {
    id: String,
    text: String,
    button: Option<Wnd>,
}

type Part = RefCell<Option<Wnd>>;

/// Is given a phrase's text id, and whether the player said it.
pub type PhraseFn = Rc<dyn Fn(&str, bool)>;

/// `CUITalkWnd`'s data.
#[derive(Default)]
pub struct TalkWndData {
    talk: RefCell<Option<TalkRef>>,
    our_name: RefCell<String>,
    others_name: RefCell<String>,
    break_disabled: Cell<bool>,
    mechanic: Cell<bool>,
    /// The layout, kept for the items made from its templates.
    xml: RefCell<Option<Rc<XmlReader>>>,
    answers: Part,
    questions: Part,
    trade_button: Part,
    exit_button: Part,
    shown_questions: RefCell<Vec<ShownQuestion>>,
    shown_answers: Cell<usize>,
    /// The player leaves the talk (the exit button, Escape, a phrase that ends it),
    /// and the host stops it.
    pub on_stop: RefCell<Option<Rc<dyn Fn()>>>,
    /// The trade button.
    pub on_trade: RefCell<Option<Rc<dyn Fn()>>>,
    /// The technician upgrade/repair button (`mechanic_mode`).
    pub on_upgrade: RefCell<Option<Rc<dyn Fn()>>>,
    /// Something was said: the phrase's text id (its voice file is named after it),
    /// and whether the player said it.
    pub on_phrase: RefCell<Option<PhraseFn>>,
}

fn part(p: &Part) -> Option<Wnd> {
    p.borrow().clone()
}

fn call(f: &RefCell<Option<Rc<dyn Fn()>>>) {
    let f = f.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

fn add_new_answers(this: &dyn Window) {
    // `CUITalkDialogWnd::AddAnswer` and `AddIconedAnswer`.
    let d = data::<TalkWndData>(this);
    let (Some(talk), Some(answers), Some(xml)) = (
        d.talk.borrow().clone(),
        part(&d.answers),
        d.xml.borrow().clone(),
    ) else {
        return;
    };
    let said = talk.answers();
    if said.len() < d.shown_answers.get() {
        // Another talk began.
        d.shown_answers.set(0);
    }
    let mut added = false;
    while d.shown_answers.get() < said.len() {
        let answer = &said[d.shown_answers.get()];
        d.shown_answers.set(d.shown_answers.get() + 1);
        let plain = if answer.actor {
            "actor_answer_item"
        } else {
            "other_answer_item"
        };
        let mut path = if answer.iconed {
            answer.template_name.clone()
        } else {
            plain.to_string()
        };
        if !xml.node_exist(&path, 0) {
            path = plain.to_string();
        }
        if !xml.node_exist(&path, 0) {
            continue;
        }
        let item: Wnd = PlainWindow::new("CUIAnswerItem");
        item.set_auto_delete(true);
        xml_init::init_window(&xml, &path, 0, &*item, true);
        let min_height = talk_attribute(&xml, &path, "min_height", 15.0);
        let footer = talk_attribute(&xml, &path, "bottom_footer", 0.0);
        let text = xml_init::create_static(&xml, &format!("{path}:content_text"), Some(&*item), 0);
        let name = xml_init::create_static(&xml, &format!("{path}:name_caption"), Some(&*item), 0);
        if answer.iconed {
            // The caption above the text, and the item's or the money's icon beside it.
            let words = if answer.caption.is_empty() {
                talk_translate(&answer.text)
            } else {
                format!(
                    "{}\\n %c[250,255,232,208]{}",
                    talk_translate(&answer.caption),
                    talk_translate(&answer.text)
                )
            };
            if let Some(text) = &text {
                text.set_text(&words);
            }
            if let Some(name) = &name {
                name.set_text("");
            }
            let icon_path = format!("{path}:msg_icon");
            if xml.node_exist(&icon_path, 0)
                && !answer.texture.is_empty()
                && let Some(icon) = xml_init::create_static(&xml, &icon_path, Some(&*item), 0)
            {
                icon.init_texture(&answer.texture);
                let r = &answer.texture_rect;
                if r[2] - r[0] != 0.0 || r[3] - r[1] != 0.0 {
                    icon.set_texture_rect(Rect::new(r[0], r[1], r[2], r[3]));
                }
                icon.set_stretch_texture(true);
            }
        } else {
            if let Some(name) = &name {
                name.set_text(&if answer.actor {
                    d.our_name.borrow().clone()
                } else {
                    d.others_name.borrow().clone()
                });
            }
            if let Some(text) = &text {
                text.set_text(&talk_translate(&answer.text));
            }
            let on_phrase = d.on_phrase.borrow().clone();
            if let Some(on_phrase) = on_phrase {
                on_phrase(&answer.text, answer.actor);
            }
        }
        let mut height = min_height;
        if let Some(text) = &text {
            text.adjust_height_to_text();
            height = max_f32(min_height, text.get_wnd_pos().y + text.get_height());
        }
        item.set_height(height + footer);
        answers.add_window(&item, true);
        added = true;
    }
    if added {
        answers.scroll_to_end();
    }
}

fn rebuild_questions(this: &dyn Window) {
    // `CUITalkWnd::UpdateQuestions`' listing, and `CUITalkDialogWnd::AddQuestion`.
    let d = data::<TalkWndData>(this);
    let (Some(talk), Some(questions), Some(xml)) = (
        d.talk.borrow().clone(),
        part(&d.questions),
        d.xml.borrow().clone(),
    ) else {
        return;
    };
    let asked = talk.questions();
    {
        let shown = d.shown_questions.borrow();
        if asked.len() == shown.len()
            && asked
                .iter()
                .zip(shown.iter())
                .all(|(a, s)| a.id == s.id && a.text == s.text)
        {
            return;
        }
    }
    questions.clear_view();
    d.shown_questions.borrow_mut().clear();
    let path = "question_item";
    if !xml.node_exist(path, 0) {
        return;
    }
    let min_height = talk_attribute(&xml, path, "min_height", 15.0);
    for question in &asked {
        let item: Wnd = PlainWindow::new("CUIQuestionItem");
        item.set_auto_delete(true);
        xml_init::init_window(&xml, path, 0, &*item, true);
        let text =
            xml_init::create_3t_button(&xml, &format!("{path}:content_text"), Some(&*item), 0);
        let number = xml_init::create_static(&xml, &format!("{path}:num_text"), Some(&*item), 0);
        let place = d.shown_questions.borrow().len() + 1;
        if let Some(number) = number.filter(|_| place <= 10) {
            number.set_text(&format!("{}.", if place == 10 { 0 } else { place }));
        }
        let mut height = min_height;
        if let Some(text) = &text {
            text.set_text(&talk_translate(&question.text));
            text.adjust_height_to_text();
            text.set_message_target(Some(this));
            height = max_f32(min_height, text.get_wnd_pos().y + text.get_height());
        }
        item.set_height(height);
        questions.add_window(&item, true);
        d.shown_questions.borrow_mut().push(ShownQuestion {
            id: question.id.clone(),
            text: question.text.clone(),
            button: text,
        });
    }
}

fn ask(this: &dyn Window, index: usize) {
    let d = data::<TalkWndData>(this);
    let Some(talk) = d.talk.borrow().clone() else {
        return;
    };
    // A copy, as asking builds the list again.
    let Some(id) = d.shown_questions.borrow().get(index).map(|q| q.id.clone()) else {
        return;
    };
    talk.ask(&id);
}

/// `CUITalkWnd`'s methods that are not virtual.
pub trait TalkWndExt: Window {
    fn tw(&self) -> &TalkWndData {
        data::<TalkWndData>(self.as_window())
    }

    /// Builds it from talk.xml. Returns false if the game has none.
    fn init_talk(&self) -> bool {
        let this = self.as_window();
        let d = self.tw();
        *d.xml.borrow_mut() = None;
        let mut xml = XmlReader::new();
        if !with_ui(|ui| ui.load_xml(&mut xml, "talk.xml", "ui")).unwrap_or(false) {
            return false;
        }
        let xml = Rc::new(xml);
        *d.xml.borrow_mut() = Some(xml.clone());
        xml_init::init_window(&xml, "main", 0, this, false);
        for background in [
            "top_background",
            "bottom_background",
            "right_character_icon",
            "left_character_icon",
        ] {
            xml_init::create_static(&xml, background, Some(this), 0);
        }

        // Call of Pripyat and Clear Sky have `frame_bottom` (the player's phrases) and
        // `frame_top` (the talk). Shadow of Chernobyl has two frame lines, with the
        // talk's first.
        let mut top = xml_init::create_static(&xml, "frame_top", Some(this), 0);
        let mut bottom = xml_init::create_static(&xml, "frame_bottom", Some(this), 0);
        for (frame, index) in [(&mut top, 0), (&mut bottom, 1)] {
            if frame.is_none() && xml.node_exist("frame_line_window", index) {
                let line: Wnd = FrameLine::new("CUIFrameLineWnd");
                line.set_auto_delete(true);
                this.attach_child(&line);
                xml_init::init_frame_line(&xml, "frame_line_window", index, &*line);
                *frame = Some(line);
            }
        }
        *d.answers.borrow_mut() = xml_init::create_scroll_view(
            &xml,
            "answers_list",
            Some(top.as_deref().unwrap_or(this)),
        );
        *d.questions.borrow_mut() = xml_init::create_scroll_view(
            &xml,
            "questions_list",
            Some(bottom.as_deref().unwrap_or(this)),
        );
        *d.trade_button.borrow_mut() = xml_init::create_3t_button(&xml, "button", Some(this), 0);
        *d.exit_button.borrow_mut() =
            xml_init::create_3t_button(&xml, "button_exit", Some(this), 0);
        for button in [&d.trade_button, &d.exit_button] {
            if let Some(button) = part(button) {
                button.set_message_target(Some(this));
            }
        }
        d.answers.borrow().is_some() && d.questions.borrow().is_some()
    }

    /// Sets the talk to show, with the two names for what is said.
    /// `break_disabled`: the person's scripts don't let the player leave (no exit
    /// by key). `trade`: the person trades (the trade button shows).
    fn set_talk(
        &self,
        talk: Option<TalkRef>,
        our_name: &str,
        others_name: &str,
        break_disabled: bool,
        trade: bool,
    ) {
        let this = self.as_window();
        let d = self.tw();
        let none = talk.is_none();
        *d.talk.borrow_mut() = talk;
        if none {
            // What's listed stays until the next talk, as a click on it may be what ended
            // this one.
            return;
        }
        *d.our_name.borrow_mut() = our_name.to_string();
        *d.others_name.borrow_mut() = others_name.to_string();
        d.break_disabled.set(break_disabled);
        d.mechanic.set(false);
        d.shown_answers.set(0);
        d.shown_questions.borrow_mut().clear();
        if let Some(answers) = part(&d.answers) {
            answers.clear_view();
        }
        if let Some(questions) = part(&d.questions) {
            questions.clear_view();
        }
        if let Some(button) = part(&d.trade_button) {
            button.set_text(&talk_translate("ui_st_trade"));
            button.show(trade);
        }
        if let Some(button) = part(&d.exit_button) {
            button.show(!break_disabled);
        }
        add_new_answers(this);
        rebuild_questions(this);
    }

    /// Switches the talk window's bottom button between Trade and Technician
    /// Upgrade/Repair (`CSpecificCharacter::upgrade_mode`).
    fn set_talk_mechanic(&self, mechanic: bool) {
        let d = self.tw();
        d.mechanic.set(mechanic);
        if let Some(button) = part(&d.trade_button) {
            button.set_text(&talk_translate(if mechanic {
                "ui_st_upgrade"
            } else {
                "ui_st_trade"
            }));
            if mechanic {
                button.show(true);
            }
        }
    }

    fn get_talk(&self) -> Option<TalkRef> {
        self.tw().talk.borrow().clone()
    }

    /// Returns the questions listed now (the talk's, those with a text).
    fn question_count(&self) -> usize {
        self.tw().shown_questions.borrow().len()
    }

    fn answer_count(&self) -> usize {
        self.tw().shown_answers.get()
    }
}

impl<T: Window + ?Sized> TalkWndExt for T {}

pub fn talk_wnd_update(this: &dyn Window) {
    window_update(this);
    let d = data::<TalkWndData>(this);
    let Some(talk) = d.talk.borrow().clone() else {
        return;
    };
    if !talk.active() {
        // A phrase's action ended it (or the scripts did), so the window goes with it.
        call(&d.on_stop);
        return;
    }
    talk.update();
    add_new_answers(this);
    rebuild_questions(this);
}

pub fn talk_wnd_send_message(
    this: &dyn Window,
    sender: Option<&dyn Window>,
    message: i32,
    data_of: Option<&dyn Any>,
) {
    let d = data::<TalkWndData>(this);
    if message == msg::BUTTON_CLICKED {
        let is = |p: &Part| matches!((sender, part(p)), (Some(sender), Some(button)) if button.is(sender));
        if is(&d.exit_button) {
            call(&d.on_stop);
            return;
        }
        if is(&d.trade_button) {
            if d.mechanic.get() {
                call(&d.on_upgrade);
            } else {
                call(&d.on_trade);
            }
            return;
        }
        // A question with no button is the one a click from nobody would match.
        let found = d
            .shown_questions
            .borrow()
            .iter()
            .position(|q| match (&q.button, sender) {
                (Some(button), Some(sender)) => button.is(sender),
                (None, None) => true,
                _ => false,
            });
        if let Some(index) = found {
            ask(this, index);
            return;
        }
    }
    window_send_message(this, sender, message, data_of);
}

pub fn talk_wnd_on_keyboard_action(this: &dyn Window, dik: i32, keyboard_action: i32) -> bool {
    let d = data::<TalkWndData>(this);
    if keyboard_action == msg::WINDOW_KEY_PRESSED {
        // 1..9 and 0 pick the question at that place.
        if (DIK_1..DIK_1 + 10).contains(&dik) {
            ask(this, (dik - DIK_1) as usize);
            return true;
        }
        if dik == DIK_ESCAPE {
            if !d.break_disabled.get() {
                call(&d.on_stop);
            }
            return true;
        }
    }
    window_on_keyboard_action(this, dik, keyboard_action)
}

window_type! {
    /// `CUITalkWnd`.
    pub struct TalkWnd { dlg: DialogWndData, talk: TalkWndData }
    show => dialog_show,
    on_destroy => dialog_on_destroy,
    update => talk_wnd_update,
    on_keyboard_action => talk_wnd_on_keyboard_action,
    send_message => talk_wnd_send_message,
}

impl TalkWnd {
    pub fn new() -> Rc<TalkWnd> {
        let wnd = make(TalkWnd {
            base: WindowBase::new("CUITalkWnd"),
            dlg: DialogWndData::default(),
            talk: TalkWndData::default(),
        });
        dialog_construct(&*wnd);
        wnd
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{Context, FileSystem, load_ui};

    /// A talk of two questions: asking the first is answered and leaves the second,
    /// and asking the second ends the talk.
    #[derive(Default)]
    struct TwoQuestions {
        asked: RefCell<Vec<String>>,
        updates: Cell<u32>,
    }

    impl TalkSession for TwoQuestions {
        fn active(&self) -> bool {
            !self.asked.borrow().iter().any(|id| id == "bye")
        }
        fn update(&self) {
            self.updates.set(self.updates.get() + 1);
        }
        fn ask(&self, question_id: &str) {
            self.asked.borrow_mut().push(question_id.to_string());
        }
        fn answers(&self) -> Vec<Answer> {
            let said = |text: &str, actor: bool| Answer {
                text: text.to_string(),
                speaker: 0,
                actor,
                iconed: false,
                caption: String::new(),
                texture: String::new(),
                template_name: String::new(),
                texture_rect: [0.0; 4],
            };
            let mut answers = vec![said("st_hello", false)];
            if self.asked.borrow().iter().any(|id| id == "work") {
                answers.push(said("Any work?", true));
                answers.push(said("None.", false));
            }
            answers
        }
        fn questions(&self) -> Vec<Question> {
            let question = |id: &str, text: &str| Question {
                id: id.to_string(),
                text: text.to_string(),
                number: 0,
                finalizer: false,
            };
            let mut questions = Vec::new();
            if !self.asked.borrow().iter().any(|id| id == "work") {
                questions.push(question("work", "Any work?"));
            }
            questions.push(question("bye", "Bye."));
            questions
        }
    }

    #[test]
    fn the_talk_is_listed_and_driven() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/ui/talk.xml" => Some(
                    "<w><main x=\"0\" y=\"0\" width=\"800\" height=\"600\"/><answers_list x=\"0\" y=\"0\" width=\"700\" height=\"300\"/><questions_list x=\"0\" y=\"320\" width=\"700\" height=\"200\"/>\
                     <button_exit x=\"700\" y=\"560\" width=\"80\" height=\"20\"/>\
                     <actor_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></actor_answer_item>\
                     <other_answer_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><name_caption x=\"0\" y=\"0\" width=\"100\" height=\"16\"/><content_text x=\"110\" y=\"0\" width=\"300\" height=\"16\"/></other_answer_item>\
                     <question_item x=\"0\" y=\"0\" width=\"700\" height=\"20\"><num_text x=\"0\" y=\"0\" width=\"20\" height=\"16\"/><content_text x=\"25\" y=\"0\" width=\"300\" height=\"16\"/></question_item></w>"
                        .to_string(),
                ),
                "configs/text/eng/st.xml" => Some("<string_table><string id=\"st_hello\"><text>Hello.</text></string></string_table>".to_string()),
                _ => None,
            }
            }),
            list: Rc::new(|folder: &str, _| {
                if folder == "configs/text/eng" {
                    vec!["st.xml".to_string()]
                } else {
                    Vec::new()
                }
            }),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let wnd: Wnd = TalkWnd::new();
        assert!(wnd.init_talk());
        let stops = Rc::new(Cell::new(0));
        let said: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
        let counted = stops.clone();
        *wnd.tw().on_stop.borrow_mut() = Some(Rc::new(move || counted.set(counted.get() + 1)));
        let heard = said.clone();
        *wnd.tw().on_phrase.borrow_mut() = Some(Rc::new(move |id: &str, actor: bool| {
            heard.borrow_mut().push((id.to_string(), actor))
        }));

        let talk = Rc::new(TwoQuestions::default());
        wnd.set_talk(Some(talk.clone()), "Me", "Sidorovich", false, false);
        assert!(
            wnd.answer_count() == 1
                && wnd.question_count() == 2
                && *said.borrow() == [("st_hello".to_string(), false)]
        );
        let answers = wnd.find_child("answers_list").unwrap();
        let first = answers.get_item(0).unwrap().children();
        assert!(
            first[0].get_text() == "Hello." && first[1].get_text() == "Sidorovich",
            "the phrase translated, under the name of who said it"
        );
        let questions = wnd.find_child("questions_list").unwrap();
        let line = questions.get_item(1).unwrap().children();
        assert!(line[0].get_text() == "Bye." && line[1].get_text() == "2.");

        // The first question's button clicked: it is asked, and the next update lists
        // what came of it.
        let button = questions.get_item(0).unwrap().children()[0].clone();
        wnd.send_message(Some(&*button), msg::BUTTON_CLICKED, None);
        assert_eq!(*talk.asked.borrow(), ["work"]);
        wnd.update();
        assert!(
            talk.updates.get() == 1
                && wnd.answer_count() == 3
                && wnd.question_count() == 1
                && said.borrow().len() == 3
                && said.borrow()[1] == ("Any work?".to_string(), true)
        );
        assert_eq!(answers.get_item(1).unwrap().children()[1].get_text(), "Me");

        // 2 is nobody's number now, and 1 says goodbye, and the talk being over stops
        // the window.
        assert!(
            wnd.on_keyboard_action(DIK_1 + 1, msg::WINDOW_KEY_PRESSED)
                && talk.asked.borrow().len() == 1
        );
        assert!(
            wnd.on_keyboard_action(DIK_1, msg::WINDOW_KEY_PRESSED)
                && talk.asked.borrow().len() == 2
                && stops.get() == 0
        );
        wnd.update();
        assert!(stops.get() == 1 && talk.updates.get() == 1);
        // Escape and the exit button stop it too, unless the person's scripts hold the
        // player.
        assert!(wnd.on_keyboard_action(DIK_ESCAPE, msg::WINDOW_KEY_PRESSED) && stops.get() == 2);
        let exit = wnd.find_child("button_exit").unwrap();
        wnd.send_message(Some(&*exit), msg::BUTTON_CLICKED, None);
        assert_eq!(stops.get(), 3);
        wnd.set_talk(
            Some(Rc::new(TwoQuestions::default())),
            "Me",
            "Sidorovich",
            true,
            false,
        );
        assert!(
            wnd.on_keyboard_action(DIK_ESCAPE, msg::WINDOW_KEY_PRESSED)
                && stops.get() == 3
                && !exit.is_shown()
                && wnd.answer_count() == 1
        );
        window_destroy(&*wnd);
    }
}
