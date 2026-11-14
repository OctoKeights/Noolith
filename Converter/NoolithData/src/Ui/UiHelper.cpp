// UIHelper (OpenXRay xrUICore/Windows/UIHelper... xrGame/ui/UIHelper.cpp): controls made from
// their XML node and attached to a parent.

#include "NoolithData/Ui/UiDragDrop.h"
#include "NoolithData/Ui/UiXmlInit.h"

namespace noolith::ui::XmlInit
{
namespace
{
template <class T>
T* Attach(T* w, Window* parent)
{
    if (parent)
    {
        w->SetAutoDelete(true);
        parent->AttachChild(w);
    }
    return w;
}
} // namespace

Window* CreateWindow(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    Window* w = new Window(path.c_str());
    InitWindow(xml, path, 0, w);
    return Attach(w, parent);
}

Static* CreateStatic(const XmlReader& xml, const std::string& path, Window* parent, int index)
{
    if (!xml.NavigateToNode(path, index))
        return nullptr;
    Static* w = new Static(path.c_str());
    InitStatic(xml, path, index, w, false);
    return Attach(w, parent);
}

Static* CreateTextWnd(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    Static* w = new Static(path.c_str());
    InitStatic(xml, path, 0, w, false, true);
    return Attach(w, parent);
}

ProgressBar* CreateProgressBar(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    ProgressBar* w = new ProgressBar(path.c_str());
    InitProgressBar(xml, path, 0, w);
    return Attach(w, parent);
}

Button3t* Create3tButton(const XmlReader& xml, const std::string& path, Window* parent, int index)
{
    if (!xml.NavigateToNode(path, index))
        return nullptr;
    Button3t* w = new Button3t(path.c_str());
    Init3tButton(xml, path, index, w);
    return Attach(w, parent);
}

CheckButton* CreateCheck(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    CheckButton* w = new CheckButton(path.c_str());
    InitCheck(xml, path, 0, w);
    return Attach(w, parent);
}

FrameWindow* CreateFrameWindow(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    FrameWindow* w = new FrameWindow(path.c_str());
    InitFrameWindow(xml, path, 0, w);
    return Attach(w, parent);
}

FrameLine* CreateFrameLine(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    FrameLine* w = new FrameLine(path.c_str());
    InitFrameLine(xml, path, 0, w);
    return Attach(w, parent);
}

ScrollView* CreateScrollView(const XmlReader& xml, const std::string& path, Window* parent)
{
    if (!xml.NavigateToNode(path))
        return nullptr;
    ScrollView* w = new ScrollView(path.c_str());
    InitScrollView(xml, path, 0, w);
    return Attach(w, parent);
}

DragDropList* CreateDragDropList(const XmlReader& xml, const std::string& path, Window* parent, int index)
{
    if (!xml.NavigateToNode(path, index))
        return nullptr;
    DragDropList* w = new DragDropList(path.c_str());
    InitDragDropList(xml, path, index, w);
    return Attach(w, parent);
}
} // namespace noolith::ui::XmlInit
