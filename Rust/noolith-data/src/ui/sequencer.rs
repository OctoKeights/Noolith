//! The game's sequences. The port of
//! `Converter/NoolithData/src/Ui/UiSequencer.cpp` (OpenXRay
//! xrGame/ui/UIGameTutorial: `CUISequencer` with its simple and video items,
//! and game_tutorials.xml): the intro and ending films and slides, the credits,
//! and the first tips on the screen.
//!
//! A sequence is a list of items played one after another. A simple item shows
//! statics for their times with a sound, and can wait for a key, and a video
//! item plays a film with its sound. The host plays the sounds and the films'
//! pictures, runs the script functions the items name, and pauses the game when
//! asked.
//!
//! The host's functions are called while the sequencer is at work on itself, so
//! they must not call back into it.

use crate::cpp::max_f32;
use crate::ui::core::{with_ui, Vec2};
use crate::ui::key_binding::SharedBindings;
use crate::ui::window::*;
use crate::ui::xml::{XmlNode, XmlReader};
use crate::ui::xml_init::{self, XmlScope};
use std::collections::VecDeque;
use std::rc::Rc;

fn is_on(s: &str, word: &str) -> bool {
    s.chars().count() == word.len()
        && s.chars()
            .zip(word.chars())
            .all(|(a, b)| a.to_ascii_lowercase() == b)
}

fn read_child(
    xml: &XmlReader,
    node: Option<&XmlNode>,
    tag: &str,
    index: i32,
    fallback: &str,
) -> String {
    match node.and_then(|node| node.child(tag, index)) {
        Some(child) => xml.read_of(Some(child), fallback),
        None => fallback.to_string(),
    }
}

/// Is given a name: a script function's, a sound's or a PDA section's.
pub type NameFn = Rc<dyn Fn(&str)>;
/// Answers a question about a name, such as a script function's.
pub type NameTestFn = Rc<dyn Fn(&str) -> bool>;
/// Is given a script function's name and how far the item is (0..1).
pub type FrameFn = Rc<dyn Fn(&str, f32)>;
/// Returns the length in seconds of a sound or a film, by its name.
pub type LengthFn = Rc<dyn Fn(&str) -> f32>;

/// What the sequencer asks of whoever runs it.
#[derive(Default)]
pub struct SequencerHost {
    /// Runs a script function an item names, such as "xr_effects.something".
    pub call: Option<NameFn>,
    /// `function_check_start`: false skips the item.
    pub check: Option<NameTestFn>,
    /// `function_on_frame`, with how far the item is (0..1).
    pub frame: Option<FrameFn>,
    /// Plays a 2D sound (a film's may be "<name>_l" and "<name>_r"), and returns
    /// its length in seconds, or 0 if it isn't there.
    pub play_sound: Option<LengthFn>,
    pub stop_sound: Option<NameFn>,
    /// Returns a film's length in seconds by its texture's name, or 0 if it can't
    /// be played.
    pub video_length: Option<LengthFn>,
    /// Pauses the game, or not, while an item asks for it.
    pub pause: Option<Rc<dyn Fn(bool)>>,
    pub paused: Option<Rc<dyn Fn() -> bool>>,
    /// A simple item's `pda_section` ("pda_map", "pda_tasks", ...): the PDA opens
    /// there, and empty closes it.
    pub show_pda: Option<NameFn>,
    /// Returns whether the game's windows are over the screen (the item's own
    /// window hides under them).
    pub game_window_shown: Option<Rc<dyn Fn() -> bool>>,
}

impl SequencerHost {
    fn call(&self, function: &str) {
        if let Some(call) = &self.call {
            call(function);
        }
    }

    fn pause(&self, paused: bool) {
        if let Some(pause) = &self.pause {
            pause(paused);
        }
    }

    fn paused(&self) -> bool {
        self.paused.as_ref().is_some_and(|paused| paused())
    }

    fn stop_sound(&self, sound: &str) {
        if let Some(stop_sound) = &self.stop_sound {
            stop_sound(sound);
        }
    }
}

/// What an item sees of the sequencer it is in.
struct Env<'a> {
    host: &'a SequencerHost,
    bindings: Option<&'a SharedBindings>,
    time: f32,
    main_wnd: Option<&'a Wnd>,
}

struct SubItem {
    wnd: Wnd,
    start: f32,
    length: f32,
    visible: bool,
}

struct Action {
    id: String,
    function: String,
    finalize: bool,
}

/// `CUISequenceSimpleItem`.
struct SimpleItem {
    wnd: Wnd,
    sub_items: Vec<SubItem>,
    actions: Vec<Action>,
    sound: String,
    pda_section: String,
    guard: String,
    time_start: f32,
    time_length: f32,
    sound_playing: bool,
    pda_opened: bool,
    finalized: bool,
}

/// `CUISequenceVideoItem`.
struct VideoItem {
    wnd: Wnd,
    background: Option<Wnd>,
    texture: String,
    sound: String,
    sounds: Vec<String>,
    delay: f32,
    time_start: f32,
    length: f32,
    playing: bool,
    started: bool,
    back_visible: bool,
    has_video: bool,
}

enum Kind {
    Simple(SimpleItem),
    Video(VideoItem),
}

/// `CUISequenceItem`.
struct Item {
    grab_input: bool,
    check_function: String,
    disabled_actions: Vec<String>,
    start_functions: Vec<String>,
    stop_functions: Vec<String>,
    frame_function: String,
    need_pause_on: bool,
    need_pause_off: bool,
    stored_pause: bool,
    can_be_stopped: bool,
    kind: Kind,
}

fn detach(w: &Wnd) {
    if let Some(parent) = w.get_parent() {
        parent.detach_child(&**w);
    }
}

fn stop_sounds(v: &mut VideoItem, env: &Env) {
    if env.host.stop_sound.is_some() {
        for s in &v.sounds {
            env.host.stop_sound(s);
        }
    }
    v.sounds.clear();
}

impl Item {
    fn load(xml: &XmlReader, node: &XmlNode, video: bool) -> Item {
        let n = Some(node);
        let texts = |tag: &str| {
            (0..node.child_count(tag))
                .map(|i| read_child(xml, n, tag, i, ""))
                .collect::<Vec<String>>()
        };
        let disabled_actions = texts("disabled_key");
        let start_functions = texts("function_on_start");
        let stop_functions = texts("function_on_stop");
        let check_function = read_child(xml, n, "function_check_start", 0, "");
        let frame_function = read_child(xml, n, "function_on_frame", 0, "");
        let pause = read_child(xml, n, "pause_state", 0, "ignore");
        let (kind, can_be_stopped, grab_input) = if video {
            Item::load_video(xml, node)
        } else {
            Item::load_simple(xml, node)
        };
        Item {
            grab_input,
            check_function,
            disabled_actions,
            start_functions,
            stop_functions,
            frame_function,
            need_pause_on: is_on(&pause, "on"),
            need_pause_off: is_on(&pause, "off"),
            stored_pause: false,
            can_be_stopped,
            kind,
        }
    }

    /// Reads a simple item's own part, and returns whether it can be stopped and
    /// whether it grabs the input.
    fn load_simple(xml: &XmlReader, node: &XmlNode) -> (Kind, bool, bool) {
        let n = Some(node);
        let sound = read_child(xml, n, "sound", 0, "");
        let time_length = node
            .child("length_sec", 0)
            .map_or(0.0, |length| xml.read_flt_of(Some(length), 0.0));
        let pda_section = read_child(xml, n, "pda_section", 0, "");
        // `guard_key`: the item waits for that action's key ("any" for any key).
        let guard = read_child(xml, n, "guard_key", 0, "");
        let can_be_stopped = guard.is_empty();
        let grab = read_child(xml, n, "grab_input", 0, "on");
        let grab_input = is_on(&grab, "on") || grab == "1";
        let mut actions = Vec::new();
        for i in 0..node.child_count("action") {
            let a = node.child("action", i);
            actions.push(Action {
                id: xml.read_attrib_of(a, "id", ""),
                finalize: xml.read_attrib_int_of(a, "finalize", 0) != 0,
                function: xml.read_of(a, ""),
            });
        }

        let wnd: Wnd = PlainWindow::new("Window");
        let mut sub_items = Vec::new();
        {
            let _scope = XmlScope::new(xml, n);
            xml_init::init_window(xml, "main_wnd", 0, &*wnd, false);
            let main_wnd = node.child("main_wnd", 0);
            for i in 0..main_wnd.map_or(0, |m| m.child_count("auto_static")) {
                let Some(st) = wnd
                    .find_child(&format!("auto_static_{}", i))
                    .filter(|st| try_data::<StaticData>(&**st).is_some())
                else {
                    continue;
                };
                let a = main_wnd.and_then(|m| m.child("auto_static", i));
                let (start, length) = (
                    xml.read_attrib_flt_of(a, "start_time", 0.0),
                    xml.read_attrib_flt_of(a, "length_sec", 0.0),
                );
                st.set_text_complex_mode(true);
                st.show(false);
                sub_items.push(SubItem {
                    wnd: st,
                    start,
                    length,
                    visible: false,
                });
            }
        }
        (
            Kind::Simple(SimpleItem {
                wnd,
                sub_items,
                actions,
                sound,
                pda_section,
                guard,
                time_start: -1.0,
                time_length,
                sound_playing: false,
                pda_opened: false,
                finalized: false,
            }),
            can_be_stopped,
            grab_input,
        )
    }

    /// Reads a video item's own part, and returns whether it can be stopped and
    /// whether it grabs the input.
    fn load_video(xml: &XmlReader, node: &XmlNode) -> (Kind, bool, bool) {
        let n = Some(node);
        let can_be_stopped = is_on(&read_child(xml, n, "can_be_stopped", 0, "on"), "on");
        let mut v = VideoItem {
            wnd: Static::new("Video window"),
            background: None,
            texture: String::new(),
            sound: String::new(),
            sounds: Vec::new(),
            delay: 0.0,
            time_start: 0.0,
            length: 0.0,
            playing: false,
            started: false,
            back_visible: is_on(&read_child(xml, n, "back_show", 0, "on"), "on"),
            has_video: false,
        };
        if let Some(d) = node.child("delay", 0) {
            v.delay = max_f32(xml.read_flt_of(Some(d), 0.0), 0.0);
        }
        let _scope = XmlScope::new(xml, n);
        if node.child("background", 0).is_some() {
            let background: Wnd = Static::new("Background");
            xml_init::init_static(xml, "background", 0, &*background, false, false);
            v.background = Some(background);
        }
        xml_init::init_static(xml, "video_wnd", 0, &*v.wnd, false, false);
        let video = node.child("video_wnd", 0);
        v.texture = read_child(xml, video, "texture", 0, "");
        if video.is_some() && xml.read_attrib_int_of(video, "fullscreen", 0) != 1 {
            // Not full screen: across the screen's width at the film's own shape, in the
            // middle.
            let coords = v.wnd.get_texture_rect();
            let (w, h) = if coords.width() > 0.0 {
                (coords.width(), coords.height())
            } else {
                (1024.0, 768.0)
            };
            let mut size = Vec2::new(1024.0, h * (1024.0 / w));
            if with_ui(|ui| ui.widescreen).unwrap_or(false) {
                size.y *= 1.2;
            }
            v.wnd.set_wnd_size(size);
            v.wnd.set_wnd_pos(Vec2::new(0.0, (768.0 - size.y) * 0.5));
        }
        v.sound = read_child(xml, n, "sound", 0, "");
        drop(_scope);
        (Kind::Video(v), can_be_stopped, true)
    }

    fn start(&mut self, env: &Env) {
        if let Kind::Simple(s) = &mut self.kind {
            s.time_start = -1.0;
        }
        for f in &self.start_functions {
            if !f.is_empty() {
                env.host.call(f);
            }
        }
        self.stored_pause = env.host.paused();
        if self.need_pause_on && !self.stored_pause {
            env.host.pause(true);
        }
        if self.need_pause_off && self.stored_pause {
            env.host.pause(false);
        }
        match &mut self.kind {
            Kind::Simple(s) => {
                if let Some(main_wnd) = env.main_wnd {
                    main_wnd.attach_child(&s.wnd);
                }
                if !s.sound.is_empty() {
                    if let Some(play_sound) = &env.host.play_sound {
                        play_sound(&s.sound);
                        s.sound_playing = true;
                    }
                }
                if let Some(show_pda) = &env.host.show_pda {
                    show_pda(&s.pda_section);
                    s.pda_opened = !s.pda_section.is_empty();
                }
            }
            Kind::Video(v) => {
                v.playing = true;
                v.started = false;
                v.time_start = env.time + v.delay;
                if v.back_visible {
                    if let Some(back) = env.main_wnd.and_then(|w| w.find_child("back")) {
                        back.show(true);
                    }
                }
            }
        }
    }

    fn stopped(&self, env: &Env) {
        if self.need_pause_on && !self.stored_pause {
            env.host.pause(false);
        }
        if self.need_pause_off && self.stored_pause {
            env.host.pause(true);
        }
        for f in &self.stop_functions {
            if !f.is_empty() {
                env.host.call(f);
            }
        }
    }

    /// Stops the item. Returns false if the item can't be left yet.
    fn stop(&mut self, env: &Env, force: bool) -> bool {
        match &mut self.kind {
            Kind::Simple(s) => {
                if !self.can_be_stopped && !force {
                    return false;
                }
                detach(&s.wnd);
                if s.sound_playing {
                    env.host.stop_sound(&s.sound);
                }
                s.sound_playing = false;
                if s.pda_opened {
                    if let Some(show_pda) = &env.host.show_pda {
                        show_pda("");
                    }
                }
                s.pda_opened = false;
            }
            Kind::Video(v) => {
                if !self.can_be_stopped && !force && v.playing {
                    return false;
                }
                v.playing = false;
                detach(&v.wnd);
                if let Some(background) = &v.background {
                    detach(background);
                }
                stop_sounds(v, env);
            }
        }
        self.stopped(env);
        true
    }

    fn factor(&self, env: &Env) -> f32 {
        match &self.kind {
            Kind::Simple(s) => {
                if s.time_start < 0.0 || s.time_length <= 0.0 {
                    0.0
                } else {
                    (env.time - s.time_start) / s.time_length
                }
            }
            Kind::Video(_) => 1.0,
        }
    }

    fn base_update(&self, env: &Env) {
        if !self.frame_function.is_empty() {
            if let Some(frame) = &env.host.frame {
                frame(&self.frame_function, self.factor(env));
            }
        }
    }

    fn update(&mut self, env: &Env) {
        // X-Ray starts a simple item's clock at its first frame drawn.
        if let Kind::Simple(s) = &mut self.kind {
            if s.time_start < 0.0 {
                s.time_start = env.time;
            }
        }
        self.base_update(env);
        match &mut self.kind {
            Kind::Simple(s) => {
                let now = env.time;
                for sub in &mut s.sub_items {
                    let playing = now > s.time_start + sub.start - 1e-5
                        && now < s.time_start + sub.start + sub.length + 1e-5;
                    if playing != sub.visible {
                        sub.wnd.show(playing);
                        sub.visible = playing;
                    }
                }
                if s.pda_section.is_empty() {
                    if let Some(shown) = &env.host.game_window_shown {
                        s.wnd.show(!shown());
                    }
                }
            }
            Kind::Video(v) => {
                if env.time < v.time_start {
                    return;
                }
                if !v.started {
                    v.started = true;
                    if let Some(main_wnd) = env.main_wnd {
                        if let Some(background) = &v.background {
                            main_wnd.attach_child(background);
                        }
                        main_wnd.attach_child(&v.wnd);
                        if let Some(back) = main_wnd.find_child("back") {
                            back.show(v.back_visible);
                        }
                    }
                    // The sound, as one or as "_l" and "_r". The film runs with it, or for its own
                    // length.
                    let mut sound_length = 0.0f32;
                    if !v.sound.is_empty() {
                        if let Some(play_sound) = &env.host.play_sound {
                            sound_length = play_sound(&v.sound);
                            if sound_length > 0.0 {
                                v.sounds.push(v.sound.clone());
                            } else {
                                for side in ["_l", "_r"] {
                                    let name = format!("{}{}", v.sound, side);
                                    let l = play_sound(&name);
                                    if l > 0.0 {
                                        v.sounds.push(name);
                                    }
                                    sound_length = max_f32(sound_length, l);
                                }
                            }
                        }
                    }
                    let video_length = env
                        .host
                        .video_length
                        .as_ref()
                        .map_or(0.0, |video_length| video_length(&v.texture));
                    v.length = if sound_length > 0.0 {
                        sound_length
                    } else {
                        video_length
                    };
                    v.has_video = video_length > 0.0;
                }
                if env.time >= v.time_start + v.length {
                    v.playing = false;
                }
            }
        }
    }

    fn on_key_press(&mut self, env: &Env, dik: i32) {
        let Kind::Simple(s) = &mut self.kind else {
            return;
        };
        let binded = |action: &str| {
            env.bindings
                .is_some_and(|b| b.borrow().is_binded(action, dik))
        };
        if !self.can_be_stopped && (s.guard == "any" || env.bindings.is_none() || binded(&s.guard))
        {
            self.can_be_stopped = true;
        }
        for a in &s.actions {
            if binded(&a.id) {
                if !a.function.is_empty() {
                    env.host.call(&a.function);
                }
                if a.finalize {
                    self.can_be_stopped = true;
                    self.stop_functions.clear();
                    s.finalized = true;
                }
            }
        }
    }

    fn is_playing(&self, env: &Env) -> bool {
        match &self.kind {
            Kind::Simple(s) => {
                if s.finalized {
                    false
                } else if s.time_start < 0.0 {
                    true
                } else {
                    s.time_start + s.time_length > env.time
                }
            }
            Kind::Video(v) => v.playing,
        }
    }

    fn allow_key(&self, env: &Env, dik: i32) -> bool {
        let action = env
            .bindings
            .map_or_else(String::new, |b| b.borrow().bind_of_key(dik));
        !self.disabled_actions.contains(&action)
    }

    /// Does what the item's destructor does.
    fn destroy(&mut self, env: &Env) {
        match &mut self.kind {
            Kind::Simple(s) => {
                if !s.sound.is_empty() && s.sound_playing {
                    env.host.stop_sound(&s.sound);
                }
                window_destroy(&*s.wnd);
            }
            Kind::Video(v) => {
                stop_sounds(v, env);
                window_destroy(&*v.wnd);
                if let Some(background) = &v.background {
                    window_destroy(&**background);
                }
            }
        }
    }
}

/// `CUISequencer`.
#[derive(Default)]
pub struct Sequencer {
    pub host: SequencerHost,
    pub bindings: Option<SharedBindings>,
    window: Option<Wnd>,
    items: VecDeque<Item>,
    name: String,
    global_sound: String,
    start_function: String,
    stop_function: String,
    active: bool,
    persistent: bool,
    play_each_item: bool,
    over_main_menu: bool,
    need_pause_on: bool,
    need_pause_off: bool,
    stored_pause: bool,
    time: f32,
}

macro_rules! env {
    ($s:ident) => {
        Env {
            host: &$s.host,
            bindings: $s.bindings.as_ref(),
            time: $s.time,
            main_wnd: $s.window.as_ref(),
        }
    };
}

impl Sequencer {
    pub fn new() -> Sequencer {
        Sequencer::default()
    }

    fn pop_front(&mut self) {
        if let Some(mut item) = self.items.pop_front() {
            item.destroy(&env!(self));
        }
    }

    fn clear_items(&mut self) {
        while !self.items.is_empty() {
            self.pop_front();
        }
    }

    /// `CUISequencer::GetNextItem`: the items whose check function says no are
    /// skipped. Returns true if there is an item to play at the front.
    fn next_item(&mut self) -> bool {
        while let Some(item) = self.items.front() {
            let passes = item.check_function.is_empty()
                || self
                    .host
                    .check
                    .as_ref()
                    .is_none_or(|check| check(&item.check_function));
            if passes {
                return true;
            }
            self.pop_front();
        }
        false
    }

    fn start_front(&mut self) {
        let env = env!(self);
        if let Some(item) = self.items.front_mut() {
            item.start(&env);
        }
    }

    /// `CUISequencer::Start`. Returns false if game_tutorials.xml has no such
    /// sequence.
    pub fn start(&mut self, sequence_name: &str, now: f32) -> bool {
        if self.active {
            self.destroy();
        }
        let mut xml = XmlReader::new();
        let Some(widescreen) = with_ui(|ui| {
            ui.load_xml(&mut xml, "game_tutorials.xml", "ui")
                .then_some(ui.widescreen)
        })
        .flatten() else {
            return false;
        };
        let Some(root) = xml.navigate_to_node(sequence_name, 0) else {
            return false;
        };
        let count = root.child_count("item");
        if count <= 0 {
            return false;
        }
        xml.set_local_root(Some(root));

        self.time = now;
        self.name = sequence_name.to_string();
        let window: Wnd = PlainWindow::new("Window");
        self.play_each_item = xml.read_int("play_each_item", 0, 0) != 0;
        self.persistent = root.child("persistent", 0).is_some();
        self.over_main_menu = root.child("over_main_menu", 0).is_some();
        let wide = widescreen && root.child("global_wnd_16", 0).is_some();
        xml_init::init_window(
            &xml,
            if wide { "global_wnd_16" } else { "global_wnd" },
            0,
            &*window,
            false,
        );
        self.window = Some(window);
        let global = root.child("global_wnd", 0);
        let pause = read_child(&xml, global, "pause_state", 0, "ignore");
        self.need_pause_on = is_on(&pause, "on");
        self.need_pause_off = is_on(&pause, "off");
        self.global_sound = read_child(&xml, global, "sound", 0, "");
        self.start_function = read_child(&xml, global, "function_on_start", 0, "");
        self.stop_function = read_child(&xml, global, "function_on_stop", 0, "");

        for i in 0..count {
            let Some(node) = root.child("item", i) else {
                continue;
            };
            let video = is_on(&xml.read_attrib_of(Some(node), "type", ""), "video");
            self.items.push_back(Item::load(&xml, node, video));
        }

        self.active = true;
        self.stored_pause = self.host.paused();
        if self.need_pause_on && !self.stored_pause {
            self.host.pause(true);
        }
        if self.need_pause_off && self.stored_pause {
            self.host.pause(false);
        }
        if self.next_item() {
            self.start_front();
        }
        if !self.global_sound.is_empty() {
            if let Some(play_sound) = &self.host.play_sound {
                play_sound(&self.global_sound);
            }
        }
        if !self.start_function.is_empty() {
            self.host.call(&self.start_function);
        }
        true
    }

    fn destroy(&mut self) {
        let stop = std::mem::take(&mut self.stop_function);
        if !self.global_sound.is_empty() {
            self.host.stop_sound(&self.global_sound);
        }
        self.global_sound.clear();
        self.clear_items();
        if let Some(window) = self.window.take() {
            window_destroy(&*window);
        }
        self.active = false;
        self.name.clear();
        if !stop.is_empty() {
            self.host.call(&stop);
        }
    }

    /// `CUISequencer::Stop`: the item stops (or, with `play_each_item`, the next
    /// starts).
    pub fn stop(&mut self) {
        if !self.active {
            return;
        }
        if !self.items.is_empty() {
            if self.play_each_item {
                self.next();
                return;
            }
            let env = env!(self);
            if let Some(item) = self.items.front_mut() {
                item.stop(&env, true);
            }
        }
        if self.need_pause_on && !self.stored_pause {
            self.host.pause(false);
        }
        if self.need_pause_off && self.stored_pause {
            self.host.pause(true);
        }
        self.destroy();
    }

    pub fn next(&mut self) {
        let env = env!(self);
        let Some(item) = self.items.front_mut() else {
            return;
        };
        if !item.stop(&env, false) {
            return;
        }
        self.pop_front();
        if !self.items.is_empty() && self.next_item() {
            self.start_front();
        }
    }

    pub fn on_frame(&mut self, now: f32) {
        self.time = now;
        if !self.active {
            return;
        }
        if self.items.is_empty() {
            self.stop();
            return;
        }
        let playing = {
            let env = env!(self);
            self.items.front().is_some_and(|item| item.is_playing(&env))
        };
        if !playing {
            self.next();
        }
        if self.items.is_empty() {
            self.stop();
            return;
        }
        let env = env!(self);
        if let Some(item) = self.items.front_mut() {
            item.update(&env);
        }
        if let Some(window) = &self.window {
            window.update();
        }
    }

    pub fn draw(&self) {
        if let Some(window) = self.window.as_ref().filter(|w| self.active && w.is_shown()) {
            window.draw();
        }
    }

    /// A key or mouse button is pressed. Returns true if the sequence takes it (it
    /// grabs the input, or the key stopped it), or false if the game gets it too.
    pub fn on_key_press(&mut self, dik: i32) -> bool {
        if !self.active {
            return false;
        }
        let env = env!(self);
        let mut allowed = true;
        if let Some(item) = self.items.front_mut() {
            item.on_key_press(&env, dik);
            allowed = item.allow_key(&env, dik);
        }
        // Escape leaves the sequence (unless the item disables it).
        if allowed
            && self
                .bindings
                .as_ref()
                .is_some_and(|b| b.borrow().is_binded("quit", dik))
        {
            self.stop();
            return true;
        }
        !allowed || self.grabs_input()
    }

    /// Returns, for other input (releases, the mouse), true while the item grabs
    /// the input.
    pub fn grabs_input(&self) -> bool {
        self.active && self.items.front().is_some_and(|item| item.grab_input)
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn persistent(&self) -> bool {
        self.persistent
    }

    pub fn over_main_menu(&self) -> bool {
        self.over_main_menu
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn main_wnd(&self) -> Option<Wnd> {
        self.window.clone()
    }

    /// Returns the film playing now (its texture), or empty for none.
    pub fn playing_video(&self) -> String {
        match self
            .items
            .front()
            .filter(|_| self.active)
            .map(|item| &item.kind)
        {
            Some(Kind::Video(v)) if v.started && v.playing && v.has_video => v.texture.clone(),
            _ => String::new(),
        }
    }

    /// Returns how long the film has played.
    pub fn playing_video_time(&self) -> f32 {
        match self
            .items
            .front()
            .filter(|_| self.active)
            .map(|item| &item.kind)
        {
            Some(Kind::Video(v)) if v.started => self.time - v.time_start,
            _ => 0.0,
        }
    }

    pub fn items_left(&self) -> usize {
        self.items.len()
    }
}

impl Drop for Sequencer {
    fn drop(&mut self) {
        self.clear_items();
        if let Some(window) = self.window.take() {
            window_destroy(&*window);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{load_ui, Context, FileSystem};
    use crate::ui::input::KeyBindings;
    use std::cell::RefCell;

    #[test]
    fn a_sequence_plays_its_items_in_turn() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/default_controls.ltx" => Some("bind quit kESCAPE\nbind use kF\n".to_string()),
                "configs/ui/game_tutorials.xml" => Some(
                    "<window><intro><global_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><function_on_stop>fx.end</function_on_stop></global_wnd>\
                     <item type=\"video\"><video_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\" fullscreen=\"1\"><texture>film</texture></video_wnd><sound>film_snd</sound></item>\
                     <item><length_sec>2</length_sec><guard_key>use</guard_key><function_on_start>fx.tip</function_on_start>\
                     <main_wnd x=\"0\" y=\"0\" width=\"1024\" height=\"768\"><auto_static x=\"10\" y=\"10\" width=\"200\" height=\"40\" start_time=\"1\" length_sec=\"5\"/></main_wnd></item>\
                     <item><function_check_start>fx.never</function_check_start><length_sec>9</length_sec></item></intro></window>"
                        .to_string(),
                ),
                _ => None,
            }
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let bindings: SharedBindings = Rc::new(RefCell::new(KeyBindings::default()));
        bindings.borrow_mut().load(&fs);
        let log: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let mut seq = Sequencer::new();
        seq.bindings = Some(bindings);
        let l = log.clone();
        seq.host.call = Some(Rc::new(move |f: &str| {
            l.borrow_mut().push(format!("call {}", f))
        }));
        seq.host.check = Some(Rc::new(|f: &str| f != "fx.never"));
        let l = log.clone();
        seq.host.play_sound = Some(Rc::new(move |s: &str| {
            l.borrow_mut().push(format!("play {}", s));
            if s == "film_snd_l" {
                4.0
            } else {
                0.0
            }
        }));
        let l = log.clone();
        seq.host.stop_sound = Some(Rc::new(move |s: &str| {
            l.borrow_mut().push(format!("stop {}", s))
        }));
        seq.host.video_length = Some(Rc::new(|_: &str| 3.0));

        assert!(
            !seq.start("no_such", 0.0)
                && seq.start("intro", 10.0)
                && seq.is_active()
                && seq.items_left() == 3
                && seq.grabs_input()
        );
        seq.on_frame(10.5);
        assert!(
            seq.playing_video() == "film" && seq.playing_video_time() == 0.5,
            "the film runs with its sound, found as its left side"
        );
        assert_eq!(
            *log.borrow(),
            ["play film_snd", "play film_snd_l", "play film_snd_r"]
        );
        seq.on_frame(14.0);
        assert!(
            seq.playing_video().is_empty() && seq.items_left() == 3,
            "the film is over; the next frame moves on"
        );
        seq.on_frame(14.1);
        assert!(
            seq.items_left() == 2
                && log.borrow().contains(&"stop film_snd_l".to_string())
                && log.borrow().last().unwrap() == "call fx.tip"
        );
        // The tip shows its static from one second in, and waits for the use key past
        // its two.
        let tip = seq.main_wnd().unwrap().find_child("auto_static_0").unwrap();
        assert!(!tip.is_shown());
        seq.on_frame(15.5);
        assert!(tip.is_shown());
        seq.on_frame(17.0);
        assert_eq!(seq.items_left(), 2, "its time is over, but it is guarded");
        assert!(
            seq.on_key_press(0x21),
            "F, the use key: the sequence grabs it"
        );
        seq.on_frame(17.1);
        assert!(
            !seq.is_active() && log.borrow().last().unwrap() == "call fx.end",
            "the last item's check says no: the sequence is over"
        );
        // Escape leaves a sequence.
        assert!(seq.start("intro", 0.0) && seq.on_key_press(0x01) && !seq.is_active());
    }
}
