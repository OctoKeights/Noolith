//! `UIHelper`. The port of `Converter/NoolithData/src/Ui/UiHelper.cpp`
//! (OpenXRay xrGame/ui/UIHelper.cpp): controls made from their XML node and
//! attached to a parent. Each gives nothing when the node is not there. They
//! are `xml_init::create_...` too.

use crate::ui::controls::*;
use crate::ui::drag_drop::{init_drag_drop_list, DragDropList};
use crate::ui::window::*;
use crate::ui::xml::XmlReader;
use crate::ui::xml_init::*;

fn attach(w: Wnd, parent: Option<&dyn Window>) -> Wnd {
    if let Some(parent) = parent {
        w.set_auto_delete(true);
        parent.attach_child(&w);
    }
    w
}

pub fn create_window(xml: &XmlReader, path: &str, parent: Option<&dyn Window>) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = PlainWindow::new(path);
    init_window(xml, path, 0, &*w, true);
    Some(attach(w, parent))
}

pub fn create_static(
    xml: &XmlReader,
    path: &str,
    parent: Option<&dyn Window>,
    index: i32,
) -> Option<Wnd> {
    xml.navigate_to_node(path, index)?;
    let w: Wnd = Static::new(path);
    init_static(xml, path, index, &*w, false, false);
    Some(attach(w, parent))
}

pub fn create_text_wnd(xml: &XmlReader, path: &str, parent: Option<&dyn Window>) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = Static::new(path);
    init_static(xml, path, 0, &*w, false, true);
    Some(attach(w, parent))
}

pub fn create_progress_bar(
    xml: &XmlReader,
    path: &str,
    parent: Option<&dyn Window>,
) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = ProgressBar::new(path);
    init_progress_bar(xml, path, 0, &*w);
    Some(attach(w, parent))
}

pub fn create_3t_button(
    xml: &XmlReader,
    path: &str,
    parent: Option<&dyn Window>,
    index: i32,
) -> Option<Wnd> {
    xml.navigate_to_node(path, index)?;
    let w: Wnd = Button3t::new(path);
    init_3t_button(xml, path, index, &*w);
    Some(attach(w, parent))
}

pub fn create_check(xml: &XmlReader, path: &str, parent: Option<&dyn Window>) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = CheckButton::new(path);
    init_check(xml, path, 0, &*w);
    Some(attach(w, parent))
}

pub fn create_frame_window(
    xml: &XmlReader,
    path: &str,
    parent: Option<&dyn Window>,
) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = FrameWindow::new(path);
    init_frame_window(xml, path, 0, &*w);
    Some(attach(w, parent))
}

pub fn create_frame_line(xml: &XmlReader, path: &str, parent: Option<&dyn Window>) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = FrameLine::new(path);
    init_frame_line(xml, path, 0, &*w);
    Some(attach(w, parent))
}

pub fn create_scroll_view(xml: &XmlReader, path: &str, parent: Option<&dyn Window>) -> Option<Wnd> {
    xml.navigate_to_node(path, 0)?;
    let w: Wnd = ScrollView::new(path);
    init_scroll_view(xml, path, 0, &*w);
    Some(attach(w, parent))
}

pub fn create_drag_drop_list(
    xml: &XmlReader,
    path: &str,
    parent: Option<&dyn Window>,
    index: i32,
) -> Option<Wnd> {
    xml.navigate_to_node(path, index)?;
    let w: Wnd = DragDropList::new(path);
    init_drag_drop_list(xml, path, index, &*w);
    Some(attach(w, parent))
}
