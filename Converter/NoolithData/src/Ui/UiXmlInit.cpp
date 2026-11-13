#include "NoolithData/Ui/UiXmlInit.h"

#include "NoolithData/Ui/UiInput.h"

#include <cmath>
#include <cstdlib>

namespace noolith::ui::XmlInit
{
namespace
{
constexpr float kPi = 3.14159265f;

/**
 * Reads a node's children as CUIXmlInit does: with the node as the local root while it lives, so
 * that "text" means this node's <text> (not the first same-named node's) when several nodes share
 * a path and differ by index.
 */
class ScopedRoot
{
public:
    ScopedRoot(const XmlReader& reader, const XmlNode* node) : xml(const_cast<XmlReader&>(reader)), saved(reader.LocalRoot()) { xml.SetLocalRoot(node); }
    ~ScopedRoot() { xml.SetLocalRoot(saved); }
    ScopedRoot(const ScopedRoot&) = delete;
    ScopedRoot& operator=(const ScopedRoot&) = delete;

private:
    XmlReader& xml;
    const XmlNode* saved;
};

TextAlign ParseTextAlign(const std::string& s, TextAlign def)
{
    if (s == "c")
        return TextAlign::Center;
    if (s == "r")
        return TextAlign::Right;
    if (s == "l")
        return TextAlign::Left;
    return def;
}

VTextAlign ParseVTextAlign(const std::string& s, VTextAlign def)
{
    if (s == "c")
        return VTextAlign::Center;
    if (s == "b")
        return VTextAlign::Bottom;
    if (s == "t")
        return VTextAlign::Top;
    return def;
}

Alignment ParseAlignment(const std::string& s)
{
    if (s == "c")
        return Alignment::Center;
    if (s == "r")
        return Alignment::Right;
    if (s == "t")
        return Alignment::Top;
    if (s == "b")
        return Alignment::Bottom;
    if (s == "l")
        return Alignment::Left;
    return Alignment::None;
}
} // namespace

Color GetColor(const XmlReader& xml, const XmlNode* node, Color def)
{
    if (!node)
        return def;
    const std::string name = xml.ReadAttrib(node, "color");
    Color named;
    if (!name.empty() && HasUI() && UI().colors.Find(name, named))
        return named;
    const int a = xml.ReadAttribInt(node, "a", static_cast<int>(ColorA(def)));
    const int r = xml.ReadAttribInt(node, "r", static_cast<int>(ColorR(def)));
    const int g = xml.ReadAttribInt(node, "g", static_cast<int>(ColorG(def)));
    const int b = xml.ReadAttribInt(node, "b", static_cast<int>(ColorB(def)));
    return ColorArgb(a & 0xFF, r & 0xFF, g & 0xFF, b & 0xFF);
}

Color GetColor(const XmlReader& xml, const std::string& path, int index, Color def)
{
    return GetColor(xml, xml.NavigateToNode(path, index), def);
}

bool InitFont(const XmlReader& xml, const std::string& path, int index, Color& color, const Font*& font)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    color = GetColor(xml, node, kWhite);
    font = nullptr;
    const std::string name = xml.ReadAttrib(node, "font");
    if (!name.empty() && HasUI())
        font = UI().FontByName(name);
    return font != nullptr;
}

bool InitAlignment(const XmlReader& xml, const std::string& path, int index, Window* w)
{
    const std::string a = xml.ReadAttrib(path, index, "alignment");
    w->SetAlignment(ParseAlignment(a));
    return true;
}

bool InitWindow(const XmlReader& xml, const std::string& path, int index, Window* w, bool fatal)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
    {
        if (fatal && HasUI())
            UI().Warn("XML node " + path + " not found in " + xml.FileName());
        return false;
    }
    const float x = xml.ReadAttribFlt(node, "x"), y = xml.ReadAttribFlt(node, "y");
    const float width = xml.ReadAttribFlt(node, "width"), height = xml.ReadAttribFlt(node, "height");
    w->SetWndPos(Vec2(x, y));
    w->SetWndSize(Vec2(width, height));
    w->SetAlignment(ParseAlignment(xml.ReadAttrib(node, "alignment")));
    const XmlNode* windowName = node->Child("window_name");
    const std::string name = windowName ? xml.Read(windowName, "") : std::string();
    if (!name.empty())
        w->SetWindowName(name);
    InitAutoStaticGroup(xml, path, index, w);
    return true;
}

bool InitAutoStaticGroup(const XmlReader& xml, const std::string& path, int index, Window* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    int statics = 0, lines = 0;
    ScopedRoot scope(xml, node);
    for (const auto& child : node->children)
    {
        if (child->name == "auto_static")
        {
            Static* s = new Static(("auto_static_" + std::to_string(statics++)).c_str());
            s->SetAutoDelete(true);
            const std::string savedName = s->WindowName();
            InitStatic(xml, "auto_static", statics - 1, s, false);
            s->SetWindowName(savedName);
            w->AttachChild(s);
        }
        else if (child->name == "auto_frameline")
        {
            FrameLine* f = new FrameLine(("auto_frameline_" + std::to_string(lines++)).c_str());
            f->SetAutoDelete(true);
            InitFrameLine(xml, "auto_frameline", lines - 1, f);
            w->AttachChild(f);
        }
    }
    return true;
}

bool InitText(const XmlReader& xml, const std::string& path, int index, TextLines* text)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    Color color;
    const Font* font;
    InitFont(xml, path, index, color, font);
    if (font)
        text->SetFont(font);
    text->SetTextColor(color);
    // Only given alignments change what the control set (a button's centred text stays centred).
    text->SetTextAlignment(ParseTextAlign(xml.ReadAttrib(node, "align"), text->GetTextAlignment()));
    text->SetVTextAlignment(ParseVTextAlign(xml.ReadAttrib(node, "vert_align"), text->GetVTextAlignment()));
    text->SetTextComplexMode(xml.ReadAttribInt(node, "complex_mode", 0) != 0);
    const Vec2 offset = text->GetTextOffset();
    text->SetTextOffset(Vec2(xml.ReadAttribFlt(node, "x", offset.x), xml.ReadAttribFlt(node, "y", offset.y)));
    const std::string id = node->text;
    if (!id.empty())
        text->SetText(HasUI() ? UI().strings.Translate(id) : id);
    return true;
}

bool InitTexture(const XmlReader& xml, const std::string& path, int index, Static* w)
{
    // The stretch setting holds with or without a texture in the layout (one may be given later).
    w->SetStretchTexture(xml.ReadAttribInt(path, index, "stretch", 0) != 0);
    const XmlNode* node = xml.NavigateToNode(xml.NavigateToNode(path, index), "texture", 0);
    if (!node)
        return false;
    const std::string shader = xml.ReadAttrib(node, "shader", "hud\\default");
    if (!node->text.empty())
        w->InitTextureEx(node->text, shader);
    const float x = xml.ReadAttribFlt(node, "x"), y = xml.ReadAttribFlt(node, "y");
    const float width = xml.ReadAttribFlt(node, "width"), height = xml.ReadAttribFlt(node, "height");
    if (width != 0.0f && height != 0.0f)
        w->SetTextureRect(Rect(x, y, x + width, y + height));
    w->SetStretchTexture(xml.ReadAttribInt(path, index, "stretch", 0) != 0);
    w->SetTextureColor(GetColor(xml, node, kWhite));
    return true;
}

bool InitTextureOffset(const XmlReader& xml, const std::string& path, int index, Static* w)
{
    const XmlNode* node = xml.NavigateToNode(xml.NavigateToNode(path, index), "texture_offset", 0);
    if (!node)
        return false;
    w->SetTextureOffset(xml.ReadAttribFlt(node, "x"), xml.ReadAttribFlt(node, "y"));
    return true;
}

bool InitStatic(const XmlReader& xml, const std::string& path, int index, Static* w, bool fatal, bool textWnd)
{
    if (!InitWindow(xml, path, index, w, fatal))
        return false;
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!textWnd)
    {
        InitTexture(xml, path, index, w);
        InitTextureOffset(xml, path, index, w);
    }
    if (node->Child("text"))
    {
        ScopedRoot scope(xml, node);
        InitText(xml, "text", 0, w->TextItemControl());
    }
    const std::string mirror = xml.ReadAttrib(node, "mirror");
    if (mirror == "h")
        w->GetStaticItem().mirror = StaticItem::Mirror::Horizontal;
    else if (mirror == "v")
        w->GetStaticItem().mirror = StaticItem::Mirror::Vertical;
    else if (mirror == "b")
        w->GetStaticItem().mirror = StaticItem::Mirror::Both;
    if (xml.ReadAttribInt(node, "heading", 0) != 0)
        w->EnableHeading(true);
    const XmlNode* angle = node ? node->Attribute("heading_angle") ? node : nullptr : nullptr;
    if (angle)
    {
        w->EnableHeading(true);
        w->SetConstHeading(true);
        w->SetHeading(xml.ReadAttribFlt(node, "heading_angle") * kPi / 180.0f);
    }
    if (xml.ReadAttribInt(node, "complex_mode", 0) != 0)
        w->SetTextComplexMode(true);
    const std::string hint = xml.ReadAttrib(node, "hint");
    if (!hint.empty())
        w->SetHint(HasUI() ? UI().strings.Translate(hint) : hint);
    return true;
}

bool InitButton(const XmlReader& xml, const std::string& path, int index, Button* w)
{
    if (!InitStatic(xml, path, index, w))
        return false;
    const std::string accel = xml.ReadAttrib(path, index, "accel");
    const std::string accelExt = xml.ReadAttrib(path, index, "accel_ext");
    if (!accel.empty())
        w->AddAccelerator(KeyCodeFromName(accel));
    if (!accelExt.empty())
        w->AddAccelerator(KeyCodeFromName(accelExt));
    const std::string hint = xml.ReadAttrib(path, index, "hint");
    if (!hint.empty())
        w->SetHint(HasUI() ? UI().strings.Translate(hint) : hint);
    return true;
}

bool InitMultiTexture(const XmlReader& xml, const std::string& path, int index, Button3t* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    const XmlNode* base = node->Child("texture");
    if (base && !base->text.empty())
    {
        w->InitTexture(base->text);
        return true;
    }
    bool any = false;
    const struct
    {
        const char* name;
        Button3t::StateIndex state;
    } states[] = {{"texture_e", Button3t::S_Enabled}, {"texture_t", Button3t::S_Touched}, {"texture_d", Button3t::S_Disabled}, {"texture_h", Button3t::S_Highlighted}};
    for (const auto& s : states)
    {
        const XmlNode* n = node->Child(s.name);
        if (n && !n->text.empty())
        {
            w->InitStateTexture(s.state, n->text);
            any = true;
        }
    }
    return any;
}

bool Init3tButton(const XmlReader& xml, const std::string& path, int index, Button3t* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
    {
        if (HasUI())
            UI().Warn("XML node " + path + " not found in " + xml.FileName());
        return false;
    }
    w->SetFrameMode(xml.ReadAttribInt(node, "frame_mode", 0) != 0);
    w->SetVertical(xml.ReadAttribInt(node, "vertical", 0) != 0);
    InitWindow(xml, path, index, w);
    InitMultiTexture(xml, path, index, w);
    InitTextureOffset(xml, path, index, w);
    if (node->Child("text"))
    {
        ScopedRoot scope(xml, node);
        InitText(xml, "text", 0, w->TextItemControl());
    }
    // Per-state text colours.
    const struct
    {
        const char* name;
        Button3t::StateIndex state;
    } colors[] = {{"e", Button3t::S_Enabled}, {"d", Button3t::S_Disabled}, {"t", Button3t::S_Touched}, {"h", Button3t::S_Highlighted}};
    for (const auto& c : colors)
    {
        const XmlNode* n = xml.NavigateToNode(node, std::string("text_color:") + c.name, 0);
        if (n)
            w->SetStateTextColor(c.state, GetColor(xml, n, kWhite));
    }
    const XmlNode* soundH = node->Child("sound_h");
    const XmlNode* soundT = node->Child("sound_t");
    if (soundH)
        w->soundHover = soundH->text;
    if (soundT)
        w->soundClick = soundT->text;
    const std::string accel = xml.ReadAttrib(node, "accel");
    const std::string accelExt = xml.ReadAttrib(node, "accel_ext");
    if (!accel.empty())
        w->AddAccelerator(KeyCodeFromName(accel));
    if (!accelExt.empty())
        w->AddAccelerator(KeyCodeFromName(accelExt));
    const std::string hint = xml.ReadAttrib(node, "hint");
    if (!hint.empty())
        w->SetHint(HasUI() ? UI().strings.Translate(hint) : hint);
    return true;
}

bool InitOptionsItem(const XmlReader& xml, const std::string& path, int index, Window* w)
{
    const XmlNode* node = xml.NavigateToNode(xml.NavigateToNode(path, index), "options_item", 0);
    if (!node)
        return false;
    w->AssignOptionProps(xml.ReadAttrib(node, "entry"), xml.ReadAttrib(node, "group"));
    return true;
}

bool InitCheck(const XmlReader& xml, const std::string& path, int index, CheckButton* w)
{
    if (!InitStatic(xml, path, index, w, true, true))
        return false;
    const XmlNode* node = xml.NavigateToNode(path, index);
    const XmlNode* texture = node ? node->Child("texture") : nullptr;
    w->InitCheckButton(texture && !texture->text.empty() ? texture->text : "ui_checker");
    const struct
    {
        const char* name;
        Button3t::StateIndex state;
    } colors[] = {{"e", Button3t::S_Enabled}, {"d", Button3t::S_Disabled}, {"t", Button3t::S_Touched}, {"h", Button3t::S_Highlighted}};
    for (const auto& c : colors)
        if (const XmlNode* n = xml.NavigateToNode(node, std::string("text_color:") + c.name, 0))
            w->SetStateTextColor(c.state, GetColor(xml, n, kWhite));
    InitOptionsItem(xml, path, index, w);
    return true;
}

bool InitFrameWindow(const XmlReader& xml, const std::string& path, int index, FrameWindow* w)
{
    if (!InitWindow(xml, path, index, w))
        return false;
    const XmlNode* texture = xml.NavigateToNode(xml.NavigateToNode(path, index), "texture", 0);
    if (texture && !texture->text.empty())
        w->InitTexture(texture->text);
    w->SetTextureColor(GetColor(xml, texture, kWhite));
    return true;
}

bool InitFrameLine(const XmlReader& xml, const std::string& path, int index, FrameLine* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    w->SetVertical(xml.ReadAttribInt(node, "vertical", 0) != 0);
    InitWindow(xml, path, index, w);
    const XmlNode* texture = node->Child("texture");
    if (texture && !texture->text.empty())
        w->InitTexture(texture->text);
    w->SetTextureColor(GetColor(xml, texture, kWhite));
    w->SetStretch(xml.ReadAttribInt(node, "stretch", 1) != 0);
    if (node->Child("title"))
    {
        ScopedRoot scope(xml, node);
        InitStatic(xml, "title", 0, w->Title(), false);
    }
    return true;
}

bool InitProgressBar(const XmlReader& xml, const std::string& path, int index, ProgressBar* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    InitWindow(xml, path, index, w);
    const std::string mode = xml.ReadAttrib(node, "mode");
    if (xml.ReadAttribInt(node, "horz", 0) != 0 || mode == "horz")
        w->mode = ProgressBar::Mode::Horizontal;
    else if (mode == "back")
        w->mode = ProgressBar::Mode::Back;
    else if (mode == "down")
        w->mode = ProgressBar::Mode::Down;
    else if (mode == "from_center")
        w->mode = ProgressBar::Mode::FromCenter;
    else if (mode == "vert_from_center")
        w->mode = ProgressBar::Mode::VertFromCenter;
    else if (mode == "vert")
        w->mode = ProgressBar::Mode::Vertical;
    else
        w->mode = ProgressBar::Mode::Horizontal;
    w->SetRange(xml.ReadAttribFlt(node, "min"), xml.ReadAttribFlt(node, "max", 1.0f));
    w->inertion = xml.ReadAttribFlt(node, "inertion", 0.0f);
    {
        ScopedRoot scope(xml, node);
        // CUIProgressBar::InitProgressBar: the bar's pieces are the bar's size unless they say otherwise.
        InitStatic(xml, "progress", 0, w->Progress(), true);
        w->Progress()->SetStretchTexture(true);
        if (const XmlNode* p = node->Child("progress"); p && !p->Attribute("width"))
        {
            w->Progress()->SetWndPos(Vec2());
            w->Progress()->SetWndSize(w->GetWndSize());
        }
        if (const XmlNode* b = node->Child("background"))
        {
            InitStatic(xml, "background", 0, w->Background(), false);
            w->Background()->SetStretchTexture(true);
            if (!b->Attribute("width"))
            {
                w->Background()->SetWndPos(Vec2());
                w->Background()->SetWndSize(w->GetWndSize());
            }
        }
        if (node->Child("min_color"))
        {
            w->useColor = true;
            w->minColor = GetColor(xml, "min_color", 0, kWhite);
            w->middleColor = GetColor(xml, "middle_color", 0, kWhite);
            w->maxColor = GetColor(xml, "max_color", 0, kWhite);
        }
    }
    w->SetProgressPos(xml.ReadAttribFlt(node, "pos"));
    return true;
}

bool InitScrollView(const XmlReader& xml, const std::string& path, int index, ScrollView* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
    {
        if (HasUI())
            UI().Warn("XML node " + path + " not found in " + xml.FileName());
        return false;
    }
    InitWindow(xml, path, index, w);
    w->rightIndent = xml.ReadAttribFlt(node, "right_ident", 0.0f);
    w->leftIndent = xml.ReadAttribFlt(node, "left_ident", 0.0f);
    w->upIndent = xml.ReadAttribFlt(node, "top_indent", 0.0f);
    w->downIndent = xml.ReadAttribFlt(node, "bottom_indent", 0.0f);
    w->vertInterval = xml.ReadAttribFlt(node, "vert_interval", 0.0f);
    w->inverseDir = xml.ReadAttribInt(node, "inverse_dir", 0) != 0;
    w->scrollBarProfile = xml.ReadAttrib(node, "scroll_profile", "default");
    w->vertFlip = xml.ReadAttribInt(node, "flip_vert", 0) != 0;
    const std::string always = xml.ReadAttrib(node, "always_show_scroll", "1");
    w->fixedScrollBar = !(always == "0" || always == "false");
    w->itemsSelectable = xml.ReadAttribInt(node, "can_select", 0) != 0;
    w->InitScrollView();
    // Child <text> nodes become statics in the view.
    const int texts = node->ChildCount("text");
    ScopedRoot scope(xml, node);
    for (int i = 0; i < texts; ++i)
    {
        Static* s = new Static("text");
        s->SetTextComplexMode(true);
        s->SetWndSize(Vec2(w->GetDesiredChildWidth(), 0.0f));
        InitText(xml, "text", i, s->TextItemControl());
        s->AdjustHeightToText();
        w->AddWindow(s, true);
    }
    return true;
}

bool InitListBox(const XmlReader& xml, const std::string& path, int index, ListBox* w)
{
    if (!InitScrollView(xml, path, index, w))
        return false;
    const XmlNode* node = xml.NavigateToNode(path, index);
    w->itemHeight = xml.ReadAttribFlt(node, "item_height", 20.0f);
    if (node && node->Child("font"))
    {
        ScopedRoot scope(xml, node);
        Color color;
        const Font* font;
        InitFont(xml, "font", 0, color, font);
        w->font = font;
        w->textColor = color;
    }
    return true;
}

bool InitTabControl(const XmlReader& xml, const std::string& path, int index, TabControl* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    InitWindow(xml, path, index, w);
    InitOptionsItem(xml, path, index, w);
    w->radio = xml.ReadAttribInt(node, "radio", 0) != 0;
    const int buttons = node->ChildCount("button");
    ScopedRoot scope(xml, node);
    for (int i = 0; i < buttons; ++i)
    {
        Button3t* b = new Button3t("tab_button");
        Init3tButton(xml, "button", i, b);
        w->AddItem(b, xml.ReadAttrib("button", i, "id"));
    }
    return true;
}

bool InitEditBox(const XmlReader& xml, const std::string& path, int index, EditBox* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    InitWindow(xml, path, index, w);
    const XmlNode* texture = node->Child("texture");
    if (texture && !texture->text.empty())
        w->InitTexture(texture->text);
    if (node->Child("text"))
    {
        ScopedRoot scope(xml, node);
        InitText(xml, "text", 0, w->TextStatic()->TextItemControl());
    }
    w->TextStatic()->SetWndSize(w->GetWndSize());
    if (const XmlNode* e = xml.NavigateToNode(node, "text_color:e", 0))
        w->SetTextColor(GetColor(xml, e, kWhite));
    w->maxSymbols = xml.ReadAttribInt(node, "max_symb_count", 0);
    w->numbersOnly = xml.ReadAttribInt(node, "num_only", 0) != 0;
    w->readOnly = xml.ReadAttribInt(node, "read_only", 0) != 0;
    w->fileNameMode = xml.ReadAttribInt(node, "file_name_mode", 0) != 0;
    w->password = xml.ReadAttribInt(node, "password", 0) != 0;
    if ((w->numbersOnly || w->readOnly || w->fileNameMode || w->password) && w->maxSymbols == 0)
        w->maxSymbols = 32;
    return true;
}

bool InitComboBox(const XmlReader& xml, const std::string& path, int index, ComboBox* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    w->listLength = xml.ReadAttribInt(node, "list_length", 4);
    InitWindow(xml, path, index, w);
    InitOptionsItem(xml, path, index, w);
    if (node->Child("list_font"))
    {
        ScopedRoot scope(xml, node);
        Color color;
        const Font* font;
        InitFont(xml, "list_font", 0, color, font);
        w->listFont = font;
        w->listFontColor = color;
    }
    w->InitComboBox(w->GetWndPos(), w->GetWidth());
    Color e = kWhite, d = 0xFFAAAAAA;
    if (const XmlNode* n = xml.NavigateToNode(node, "text_color:e", 0))
        e = GetColor(xml, n, kWhite);
    if (const XmlNode* n = xml.NavigateToNode(node, "text_color:d", 0))
        d = GetColor(xml, n, d);
    w->SetTextColor(e, d);
    return true;
}

bool InitTrackBar(const XmlReader& xml, const std::string& path, int index, TrackBar* w)
{
    const XmlNode* node = xml.NavigateToNode(path, index);
    if (!node)
        return false;
    InitWindow(xml, path, index, w);
    w->InitTrackBar(w->GetWndPos(), w->GetWndSize());
    w->isInteger = xml.ReadAttribInt(node, "is_integer", 0) != 0;
    InitOptionsItem(xml, path, index, w);
    w->invert = xml.ReadAttribInt(node, "invert", 0) != 0;
    w->step = xml.ReadAttribFlt(node, "step", 0.1f);
    const float min = xml.ReadAttribFlt(node, "min", 0.0f), max = xml.ReadAttribFlt(node, "max", 0.0f);
    if (max > min)
        w->SetOptFBounds(min, max);
    if (node->Child("output_wnd"))
    {
        ScopedRoot scope(xml, node);
        Static* out = new Static("output_wnd");
        out->SetAutoDelete(true);
        InitStatic(xml, "output_wnd", 0, out, false);
        out->Enable(false);
        w->AttachChild(out);
        w->outputWindow = out;
        const std::string format = xml.ReadAttrib("output_wnd", 0, "format");
        if (!format.empty())
            w->outputFormat = format;
    }
    return true;
}
} // namespace noolith::ui::XmlInit
