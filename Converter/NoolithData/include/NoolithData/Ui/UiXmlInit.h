#pragma once

// CUIXmlInit (OpenXRay xrUICore/XML/UIXmlInitBase): sets up the windows from the UI XML files'
// attributes, the same names and defaults.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiControls.h"
#include "NoolithData/Ui/UiXml.h"

#include <string>

namespace noolith::ui
{
class MessageBox;
class DragDropList;

namespace XmlInit
{
/** Reads the paths under a node for a scope (a temporary local root), as the init functions do. */
class XmlScope
{
public:
    XmlScope(const XmlReader& reader, const XmlNode* node) : xml(const_cast<XmlReader&>(reader)), saved(reader.LocalRoot())
    {
        if (node)
            xml.SetLocalRoot(node);
    }
    ~XmlScope() { xml.SetLocalRoot(saved); }
    XmlScope(const XmlScope&) = delete;
    XmlScope& operator=(const XmlScope&) = delete;

private:
    XmlReader& xml;
    const XmlNode* saved;
};

/** CUIXmlInit::InitDragDropListEx. */
NOOLITH_DATA_API bool InitDragDropList(const XmlReader& xml, const std::string& path, int index, DragDropList* w);

// UIHelper: a control made from its node, attached to the parent (deleted with it); nullptr when
// the node isn't there.
NOOLITH_DATA_API Window* CreateWindow(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API Static* CreateStatic(const XmlReader& xml, const std::string& path, Window* parent, int index = 0);
NOOLITH_DATA_API Static* CreateTextWnd(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API ProgressBar* CreateProgressBar(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API Button3t* Create3tButton(const XmlReader& xml, const std::string& path, Window* parent, int index = 0);
NOOLITH_DATA_API CheckButton* CreateCheck(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API FrameWindow* CreateFrameWindow(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API FrameLine* CreateFrameLine(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API ScrollView* CreateScrollView(const XmlReader& xml, const std::string& path, Window* parent);
NOOLITH_DATA_API DragDropList* CreateDragDropList(const XmlReader& xml, const std::string& path, Window* parent, int index = 0);

NOOLITH_DATA_API bool InitWindow(const XmlReader& xml, const std::string& path, int index, Window* w, bool fatal = true);
NOOLITH_DATA_API bool InitStatic(const XmlReader& xml, const std::string& path, int index, Static* w, bool fatal = true, bool textWnd = false);
NOOLITH_DATA_API bool InitText(const XmlReader& xml, const std::string& path, int index, TextLines* text);
NOOLITH_DATA_API bool InitTexture(const XmlReader& xml, const std::string& path, int index, Static* w);
NOOLITH_DATA_API bool InitTextureOffset(const XmlReader& xml, const std::string& path, int index, Static* w);
NOOLITH_DATA_API bool InitButton(const XmlReader& xml, const std::string& path, int index, Button* w);
NOOLITH_DATA_API bool Init3tButton(const XmlReader& xml, const std::string& path, int index, Button3t* w);
NOOLITH_DATA_API bool InitCheck(const XmlReader& xml, const std::string& path, int index, CheckButton* w);
NOOLITH_DATA_API bool InitFrameWindow(const XmlReader& xml, const std::string& path, int index, FrameWindow* w);
NOOLITH_DATA_API bool InitFrameLine(const XmlReader& xml, const std::string& path, int index, FrameLine* w);
NOOLITH_DATA_API bool InitProgressBar(const XmlReader& xml, const std::string& path, int index, ProgressBar* w);
NOOLITH_DATA_API bool InitScrollView(const XmlReader& xml, const std::string& path, int index, ScrollView* w);
NOOLITH_DATA_API bool InitListBox(const XmlReader& xml, const std::string& path, int index, ListBox* w);
NOOLITH_DATA_API bool InitTabControl(const XmlReader& xml, const std::string& path, int index, TabControl* w);
NOOLITH_DATA_API bool InitEditBox(const XmlReader& xml, const std::string& path, int index, EditBox* w);
NOOLITH_DATA_API bool InitComboBox(const XmlReader& xml, const std::string& path, int index, ComboBox* w);
NOOLITH_DATA_API bool InitTrackBar(const XmlReader& xml, const std::string& path, int index, TrackBar* w);
/** Every <auto_static> and <auto_frameline> child as a static or frame line of w. */
NOOLITH_DATA_API bool InitAutoStaticGroup(const XmlReader& xml, const std::string& path, int index, Window* w);
/** font= and the colour of a node (InitFont); the font may come back null. */
NOOLITH_DATA_API bool InitFont(const XmlReader& xml, const std::string& path, int index, Color& color, const Font*& font);
NOOLITH_DATA_API Color GetColor(const XmlReader& xml, const std::string& path, int index, Color defaultColor);
NOOLITH_DATA_API Color GetColor(const XmlReader& xml, const XmlNode* node, Color defaultColor);
NOOLITH_DATA_API bool InitAlignment(const XmlReader& xml, const std::string& path, int index, Window* w);
/** The three button-state textures from <texture> (base + _e/_d/_t/_h) or <texture_e> etc. */
NOOLITH_DATA_API bool InitMultiTexture(const XmlReader& xml, const std::string& path, int index, Button3t* w);
/** <options_item entry="r2_sun" group="mm_opt_video_adv"/>: the control's console setting. */
NOOLITH_DATA_API bool InitOptionsItem(const XmlReader& xml, const std::string& path, int index, Window* w);
} // namespace XmlInit
} // namespace noolith::ui
