//! The HUD's message list. The port of
//! `Converter/NoolithData/src/Ui/UiMessages.cpp` (OpenXRay
//! xrGame/ui/UIMessagesWindow's single-player game log with `UIPdaMsgListItem`,
//! messages_window.xml and maingame_pda_msg.xml): the news the actor receives,
//! each with its icon, the time it came, its caption and text, shown for its
//! time.

use crate::cpp::max_f32;
use crate::game::news::GameNews;
use crate::ui::controls::*;
use crate::ui::core::{has_ui, with_ui, Rect, Vec2};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init;
use crate::window_type;
use std::cell::RefCell;
use std::rc::Rc;

/// `CUIMessagesWindow`'s data.
#[derive(Default)]
pub struct MessagesWndData {
    log: RefCell<Option<Wnd>>,
    /// Each item, with when its time is over (the UI's clock, ms).
    shown: RefCell<Vec<(Wnd, u32)>>,
}

/// `CUIMessagesWindow`'s methods that are not virtual.
pub trait MessagesWndExt: Window {
    /// Builds the list from messages_window.xml. Returns false if the game has
    /// none.
    fn init_messages(&self) -> bool {
        let this = self.as_window();
        let mut xml = XmlReader::new();
        if !with_ui(|ui| ui.load_xml(&mut xml, "messages_window.xml", "ui")).unwrap_or(false)
            || !xml.node_exist("sp_log_list", 0)
        {
            return false;
        }
        this.set_wnd_rect(Rect::new(0.0, 0.0, 1024.0, 768.0));
        let log: Wnd = ScrollView::new("CUIGameLog");
        log.set_auto_delete(true);
        this.attach_child(&log);
        xml_init::init_scroll_view(&xml, "sp_log_list", 0, &*log);
        *data::<MessagesWndData>(this).log.borrow_mut() = Some(log);
        true
    }

    /// `CUIMessagesWindow::AddIconedPdaMessage`: the news joins the list for its
    /// show time.
    fn add_news(&self, news: &GameNews) {
        let d = data::<MessagesWndData>(self.as_window());
        let Some(log) = d.log.borrow().clone() else {
            return;
        };
        if !has_ui() {
            return;
        }
        // `CUIPdaMsgListItem::InitPdaMsgListItem`: the item's parts from
        // maingame_pda_msg.xml.
        let mut xml = XmlReader::new();
        if !with_ui(|ui| ui.load_xml(&mut xml, "maingame_pda_msg.xml", "ui")).unwrap_or(false) {
            return;
        }
        let item: Wnd = PlainWindow::new("CUIPdaMsgListItem");
        item.set_auto_delete(true);
        item.set_wnd_size(Vec2::new(log.get_desired_child_width(), 10.0));
        let part = |name: &str| xml_init::create_static(&xml, name, Some(&*item), 0);
        let icon = part("icon_static");
        let time = part("time_static");
        let caption = part("caption_static");
        let text = part("msg_static").or_else(|| part("text_static"));
        part("name_static");

        // `CUIMessagesWindow::AddIconedPdaMessage`.
        if let Some(time) = &time {
            time.set_text(&format!(
                "{:02}:{:02}",
                (news.receive_time / 3_600_000) % 24,
                (news.receive_time / 60_000) % 60
            ));
            // The caption starts right after the time, however wide that is.
            time.adjust_width_to_text();
            if let Some(caption) = &caption {
                caption.set_wnd_pos(Vec2::new(
                    time.get_wnd_pos().x + time.get_width() + 3.0,
                    caption.get_wnd_pos().y,
                ));
            }
        }
        if let Some(caption) = &caption {
            caption.set_text_st(&news.caption);
        }
        if let Some(text) = &text {
            text.set_text_st(&news.text);
        }
        let r = &news.texture_rect;
        let own_rect = r[2] - r[0] != 0.0 || r[3] - r[1] != 0.0;
        if let Some(icon) = &icon {
            if !news.texture.is_empty() {
                icon.init_texture(&news.texture);
            }
            if own_rect {
                icon.set_texture_rect(Rect::new(r[0], r[1], r[2], r[3]));
                if let Some(text) = &text {
                    text.set_wnd_pos(Vec2::new(icon.get_width(), text.get_wnd_pos().y));
                }
            }
        }
        let mut height = icon.as_ref().map_or(0.0, |icon| icon.get_height());
        if let Some(text) = &text {
            text.adjust_height_to_text();
            height = max_f32(height, text.get_wnd_pos().y + text.get_height());
        }
        item.set_height(height + 3.0);
        log.add_window(&item, true);
        log.scroll_to_end();
        let end = with_ui(|ui| ui.time_ms)
            .unwrap_or(0)
            .wrapping_add(news.show_time.max(0) as u32);
        d.shown.borrow_mut().push((item, end));
    }

    fn messages_count(&self) -> usize {
        data::<MessagesWndData>(self.as_window())
            .shown
            .borrow()
            .len()
    }
}

impl<T: Window + ?Sized> MessagesWndExt for T {}

/// The messages whose time is over go.
pub fn messages_wnd_update(this: &dyn Window) {
    window_update(this);
    let d = data::<MessagesWndData>(this);
    let Some(log) = d.log.borrow().clone() else {
        return;
    };
    let Some(now) = with_ui(|ui| ui.time_ms) else {
        return;
    };
    // `CUIGameLog::Update`: a message whose time has run out leaves the list. X-Ray
    // fades it out over that time with the `ui_main_msgs_short` colour animation,
    // and here it is shown, then gone.
    let mut at = 0;
    loop {
        let Some((item, end)) = d.shown.borrow().get(at).cloned() else {
            break;
        };
        if now < end {
            at += 1;
            continue;
        }
        log.remove_window(&*item);
        d.shown.borrow_mut().remove(at);
    }
}

window_type! {
    /// `CUIMessagesWindow`.
    pub struct MessagesWnd { messages: MessagesWndData }
    update => messages_wnd_update,
}

impl MessagesWnd {
    pub fn new() -> Rc<MessagesWnd> {
        make(MessagesWnd {
            base: WindowBase::new("CUIMessagesWindow"),
            messages: MessagesWndData::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::core::{load_ui, Context, FileSystem};

    #[test]
    fn news_is_shown_for_its_time() {
        let fs = FileSystem {
            read: Rc::new(|path: &str| {
                match path {
                "configs/ui/messages_window.xml" => Some("<w><sp_log_list x=\"10\" y=\"300\" width=\"300\" height=\"200\"/></w>".to_string()),
                "configs/ui/maingame_pda_msg.xml" => Some(
                    "<w><icon_static x=\"0\" y=\"0\" width=\"40\" height=\"30\"/><time_static x=\"50\" y=\"0\" width=\"40\" height=\"16\"/>\
                     <caption_static x=\"100\" y=\"0\" width=\"150\" height=\"16\"/><msg_static x=\"50\" y=\"16\" width=\"200\" height=\"16\"/></w>"
                        .to_string(),
                ),
                _ => None,
            }
            }),
            list: Rc::new(|_, _| Vec::new()),
        };
        let ctx = Context::new_shared();
        load_ui(&ctx, &fs, 1024.0, 768.0);
        let wnd: Wnd = MessagesWnd::new();
        assert!(wnd.init_messages());
        let news = |caption: &str, show_time: i32| GameNews {
            caption: caption.to_string(),
            text: "Come and see me.".to_string(),
            show_time,
            receive_time: 13 * 3_600_000 + 5 * 60_000 + 59_000,
            ..GameNews::default()
        };
        wnd.add_news(&news("Sidorovich", 3000));
        wnd.add_news(&news("Wolf", 1000));
        wnd.update();
        let log = wnd.children()[0].clone();
        assert!(wnd.messages_count() == 2 && log.get_size() == 2);
        let item = log.get_item(0).unwrap();
        let parts = item.children();
        assert!(
            parts.len() == 4
                && parts[1].get_text() == "13:05"
                && parts[2].get_text() == "Sidorovich"
                && parts[3].get_text() == "Come and see me.",
            "the time it came, its caption and its text"
        );
        assert_eq!(
            item.get_height(),
            33.0,
            "as high as its icon, and three more"
        );
        ctx.borrow_mut().time_ms += 1000;
        wnd.update();
        assert!(
            wnd.messages_count() == 1
                && log.get_size() == 1
                && log.get_item(0).unwrap().children()[2].get_text() == "Sidorovich",
            "the one whose time is over goes"
        );
        ctx.borrow_mut().time_ms += 2000;
        wnd.update();
        assert!(wnd.messages_count() == 0 && log.get_size() == 0);
        window_destroy(&*wnd);
    }
}
