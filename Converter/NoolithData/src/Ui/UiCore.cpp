#include "NoolithData/Ui/UiCore.h"
#include "NoolithData/Ui/UiWindow.h"

#include "NoolithData/Ini.h"
#include "NoolithData/Paths.h"
#include "NoolithData/Text.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace noolith::ui
{
namespace fs = std::filesystem;

namespace
{
Context* gContext = nullptr;

std::string Slashes(std::string s)
{
    std::replace(s.begin(), s.end(), '\\', '/');
    return s;
}

bool WildcardMatch(const std::string& mask, const std::string& name)
{
    // '*' and '?' only, case-insensitively.
    std::size_t m = 0, n = 0, star = std::string::npos, match = 0;
    while (n < name.size())
    {
        if (m < mask.size() && (mask[m] == '?' || std::tolower(static_cast<unsigned char>(mask[m])) == std::tolower(static_cast<unsigned char>(name[n]))))
        {
            ++m;
            ++n;
        }
        else if (m < mask.size() && mask[m] == '*')
        {
            star = m++;
            match = n;
        }
        else if (star != std::string::npos)
        {
            m = star + 1;
            n = ++match;
        }
        else
        {
            return false;
        }
    }
    while (m < mask.size() && mask[m] == '*')
        ++m;
    return m == mask.size();
}

std::vector<std::string> SplitList(const std::string& s)
{
    std::vector<std::string> out;
    std::size_t start = 0;
    while (start <= s.size())
    {
        std::size_t end = s.find(',', start);
        if (end == std::string::npos)
            end = s.size();
        std::string item = s.substr(start, end - start);
        const auto a = item.find_first_not_of(" \t\r\n");
        const auto b = item.find_last_not_of(" \t\r\n");
        out.push_back(a == std::string::npos ? std::string() : item.substr(a, b - a + 1));
        start = end + 1;
    }
    return out;
}
} // namespace

FileSystem DiskFileSystem(const std::string& root)
{
    FileSystem f;
    const fs::path base = PathFromUtf8(root);
    f.read = [base](const std::string& path, std::string& text) {
        std::ifstream in(base / PathFromUtf8(Slashes(path)), std::ios::binary);
        if (!in)
            return false;
        std::ostringstream buffer;
        buffer << in.rdbuf();
        text = buffer.str();
        return true;
    };
    f.list = [base](const std::string& folder, const std::string& mask) {
        std::vector<std::string> names;
        std::error_code ec;
        for (const auto& entry : fs::directory_iterator(base / PathFromUtf8(Slashes(folder)), ec))
        {
            if (!entry.is_regular_file(ec))
                continue;
            const std::string name = PathToUtf8(entry.path().filename());
            if (WildcardMatch(mask, name))
                names.push_back(name);
        }
        std::sort(names.begin(), names.end());
        return names;
    };
    return f;
}

// --- TextureMaster ---------------------------------------------------------------------------

void TextureMaster::Load(const FileSystem& fs)
{
    // The <texture id x y width height/> entries of one texture file; the first definition of an id wins.
    auto add = [this](const XmlNode& parent, const std::string& fileName) {
        for (const auto& t : parent.children)
        {
            if (t->name != "texture")
                continue;
            const std::string* id = t->Attribute("id");
            if (!id)
                continue;
            auto number = [&](const char* a) {
                const std::string* v = t->Attribute(a);
                return v ? static_cast<float>(std::atof(v->c_str())) : 0.0f;
            };
            TextureInfo info;
            info.file = fileName;
            const float x = number("x"), y = number("y");
            info.rect.set(x, y, x + number("width"), y + number("height"));
            textures.emplace(*id, info);
        }
    };
    // UICore::ReadTextureInfo: every configs/ui/textures_descr/*.xml, <file name="..."> with its textures.
    bool any = false;
    for (const std::string& name : fs.list("configs/ui/textures_descr", "*.xml"))
    {
        std::string text;
        if (!fs.read("configs/ui/textures_descr/" + name, text))
            continue;
        std::unique_ptr<XmlNode> root = ParseXml(text);
        if (!root)
            continue;
        any = true;
        for (const auto& file : root->children)
        {
            if (file->name != "file")
                continue;
            if (const std::string* fileName = file->Attribute("name"))
                add(*file, *fileName);
        }
    }
    if (any)
        return;
    // Shadow of Chernobyl has no textures_descr: each description is a file of its own in configs/ui
    // (ui_iconstotal.xml, ui_common.xml, ...), <file_name> and the textures under the root, the form
    // CUITextureMaster::ParseShTexInfo reads there. The game parses the ones its windows name; all of
    // them are taken here.
    for (const std::string& name : fs.list("configs/ui", "*.xml"))
    {
        std::string text;
        if (!fs.read("configs/ui/" + name, text) || text.find("<file_name>") == std::string::npos)
            continue;
        std::unique_ptr<XmlNode> root = ParseXml(text);
        const XmlNode* fileName = root ? root->Child("file_name") : nullptr;
        if (!fileName)
            continue;
        std::string file = fileName->text;
        file.erase(0, file.find_first_not_of(" \t\r\n"));
        file.erase(file.find_last_not_of(" \t\r\n") + 1);
        if (!file.empty())
            add(*root, file);
    }
}

const TextureInfo* TextureMaster::Find(const std::string& id) const
{
    auto it = textures.find(id);
    return it == textures.end() ? nullptr : &it->second;
}

// --- Font --------------------------------------------------------------------------------------

std::vector<unsigned> Font::Codes(const std::string& utf8) const
{
    std::vector<unsigned> codes;
    if (multibyte)
    {
        // 16-bit codes: Unicode code points (the games' multibyte fonts are Unicode-indexed).
        std::size_t i = 0;
        while (i < utf8.size())
        {
            const unsigned char c = static_cast<unsigned char>(utf8[i]);
            unsigned cp = c;
            std::size_t n = 1;
            if ((c >> 5) == 0x6 && i + 1 < utf8.size())
            {
                cp = ((c & 0x1F) << 6) | (static_cast<unsigned char>(utf8[i + 1]) & 0x3F);
                n = 2;
            }
            else if ((c >> 4) == 0xE && i + 2 < utf8.size())
            {
                cp = ((c & 0x0F) << 12) | ((static_cast<unsigned char>(utf8[i + 1]) & 0x3F) << 6) | (static_cast<unsigned char>(utf8[i + 2]) & 0x3F);
                n = 3;
            }
            codes.push_back(cp & 0xFFFF);
            i += n;
        }
    }
    else
    {
        for (unsigned char c : Utf8ToCp1251(utf8))
            codes.push_back(c);
    }
    return codes;
}

const Font::Glyph* Font::GetGlyph(unsigned code) const
{
    return code < glyphs.size() ? &glyphs[code] : nullptr;
}

float Font::Width(const std::string& utf8) const
{
    float w = 0.0f;
    for (unsigned code : Codes(utf8))
        if (const Glyph* g = GetGlyph(code))
            w += g->width * scale * interval;
    return w;
}

// --- FontManager -------------------------------------------------------------------------------

void FontManager::Load(const FileSystem& fs, float screenHeight)
{
    fonts.clear();
    warnings.clear();
    const Ini fontsLtx("configs/fonts.ltx", fs.read, fs.list);
    const Ini localization("configs/localization.ltx", fs.read, fs.list);
    std::string prefix;
    if (const std::string* p = localization.ReadString("string_table", "font_prefix"))
        prefix = *p;

    // CFontManager::InitializeFonts: the sections and their XML names (CUIXmlInitBase::InitFont).
    struct Entry
    {
        const char* section;
        const char* xmlName;
    };
    static const Entry kEntries[] = {
        {"hud_font_medium", "medium"},
        {"hud_font_di", "di"},
        {"ui_font_arial_14", "arial_14"},
        {"ui_font_graffiti19_russian", "graffiti19"},
        {"ui_font_graffiti22_russian", "graffiti22"},
        {"ui_font_letterica16_russian", "letterica16"},
        {"ui_font_letterica18_russian", "letterica18"},
        {"ui_font_graff_32", "graffiti32"},
        {"ui_font_graff_50", "graffiti50"},
        {"ui_font_letter_25", "letterica25"},
        {"stat_font", "small"},
    };
    for (const Entry& e : kEntries)
    {
        if (!fontsLtx.SectionExist(e.section))
            continue;
        // The texture for the screen height: texture800 up to 600 lines, texture up to 1024, else
        // texture1600, each falling back to the next smaller one that exists.
        const char* keys[3] = {"texture800", "texture", "texture1600"};
        int index = screenHeight <= 600.0f ? 0 : screenHeight <= 1024.0f ? 1 : 2;
        std::string textureName;
        for (int k = index; k >= 0 && textureName.empty(); --k)
            if (const std::string* t = fontsLtx.ReadString(e.section, keys[k]))
                textureName = *t;
        if (textureName.empty())
            continue;
        // The character table: <texture><prefix>.ini, or without the language prefix.
        auto font = std::make_shared<Font>();
        font->name = e.xmlName;
        std::string iniText;
        std::string chosen;
        for (const std::string& candidate : {textureName + prefix, textureName})
        {
            if (fs.read("textures/" + Slashes(candidate) + ".ini", iniText))
            {
                chosen = candidate;
                break;
            }
        }
        if (chosen.empty())
        {
            warnings.push_back("font " + std::string(e.xmlName) + ": no character table textures\\" + textureName + ".ini (convert the game again)");
            continue;
        }
        font->texture = chosen;
        const Ini table(iniText, "", fs.read, fs.list);
        auto readTable = [&](const char* section, std::size_t count, bool widthIsSpan) {
            const Ini::Section* s = table.FindSection(section);
            if (!s)
                return false;
            if (const std::string* h = table.ReadString(section, "height"))
                font->height = static_cast<float>(std::atof(h->c_str()));
            font->glyphs.assign(count, Font::Glyph());
            for (const Ini::Item& item : s->data)
            {
                if (item.name == "height" || !item.hasValue)
                    continue;
                const unsigned code = static_cast<unsigned>(std::strtoul(item.name.c_str(), nullptr, 10));
                if (code >= count)
                    continue;
                const std::vector<std::string> v = SplitList(item.value);
                if (v.size() < 3)
                    continue;
                Font::Glyph& g = font->glyphs[code];
                g.x = static_cast<float>(std::atof(v[0].c_str()));
                g.y = static_cast<float>(std::atof(v[1].c_str()));
                const float x2 = static_cast<float>(std::atof(v[2].c_str()));
                g.width = widthIsSpan ? 1.0f + x2 - g.x : x2 - g.x;
            }
            return true;
        };
        if (readTable("mb_symbol_coords", 65536, true))
        {
            font->multibyte = true;
            if (font->glyphs.size() > ' ')
                font->glyphs[' '].width = 0.0f;
        }
        else if (!readTable("symbol_coords", 256, false))
        {
            // [font_size] with a width: a grid of equal cells, cpl to a line (CGameFont::Initialize's
            // last case; Call of Pripyat's HUD fonts).
            const std::string* cellWidth = table.ReadString("font_size", "width");
            const Ini::Section* s = table.FindSection("char widths");
            if (!s && cellWidth)
            {
                const float w = static_cast<float>(std::atof(cellWidth->c_str()));
                const std::string* h = table.ReadString("font_size", "height");
                const std::string* cpl = table.ReadString("font_size", "cpl");
                const unsigned perLine = cpl ? static_cast<unsigned>(std::strtoul(cpl->c_str(), nullptr, 10)) : 16u;
                font->height = h ? static_cast<float>(std::atof(h->c_str())) : w;
                if (const std::string* interval = table.ReadString("font_size", "interval"))
                    font->interval = static_cast<float>(std::atof(interval->c_str()));
                font->glyphs.assign(256, Font::Glyph());
                for (unsigned code = 0; code < 256 && perLine > 0; ++code)
                {
                    Font::Glyph& g = font->glyphs[code];
                    g.x = static_cast<float>(code % perLine) * w;
                    g.y = static_cast<float>(code / perLine) * font->height;
                    g.width = w;
                }
            }
            else if (!s)
            {
                warnings.push_back("font " + std::string(e.xmlName) + ": " + chosen + ".ini has no character table");
                continue;
            }
            else
            {
                // [char widths]: a 16 by 16 grid of cells the font's height.
                if (const std::string* h = table.ReadString("char widths", "height"))
                    font->height = static_cast<float>(std::atof(h->c_str()));
                font->glyphs.assign(256, Font::Glyph());
                for (unsigned code = 0; code < 256; ++code)
                {
                    Font::Glyph& g = font->glyphs[code];
                    g.x = static_cast<float>(code % 16) * font->height;
                    g.y = static_cast<float>(code / 16) * font->height;
                    if (const std::string* w = table.ReadString("char widths", std::to_string(code)))
                        g.width = static_cast<float>(std::atof(w->c_str()));
                }
            }
        }
        if (const std::string* size = fontsLtx.ReadString(e.section, "size"))
        {
            const float sz = static_cast<float>(std::atof(size->c_str()));
            if (sz > 0.0f)
                font->height = sz;
        }
        // X-Ray draws glyphs at their texel size in screen pixels; in UI units that is texels
        // scaled by the UI height over the screen height.
        font->scale = screenHeight > 0.0f ? kBaseHeight / screenHeight : 1.0f;
        fonts[e.xmlName] = font;
    }
}

const Font* FontManager::Get(const std::string& xmlName) const
{
    auto it = fonts.find(xmlName);
    return it == fonts.end() ? nullptr : it->second.get();
}

const Font* FontManager::Default() const
{
    if (const Font* f = Get("letterica16"))
        return f;
    return fonts.empty() ? nullptr : fonts.begin()->second.get();
}

// --- StringTable -------------------------------------------------------------------------------

void StringTable::Load(const FileSystem& fs, const std::string& wanted)
{
    strings.clear();
    language = wanted;
    if (language.empty())
    {
        const Ini localization("configs/localization.ltx", fs.read, fs.list);
        if (const std::string* l = localization.ReadString("string_table", "language"))
            language = *l;
    }
    if (language.empty() || fs.list("configs/text/" + language, "*.xml").empty())
        language = "eng";
    for (const std::string& name : fs.list("configs/text/" + language, "*.xml"))
    {
        std::string text;
        if (!fs.read("configs/text/" + language + "/" + name, text))
            continue;
        std::unique_ptr<XmlNode> root = ParseXml(text);
        if (!root)
            continue;
        for (const auto& s : root->children)
        {
            if (s->name != "string")
                continue;
            const std::string* id = s->Attribute("id");
            const XmlNode* t = s->Child("text");
            if (id && t)
                strings.emplace(*id, t->text);
        }
    }
}

std::string StringTable::Translate(const std::string& id) const
{
    auto it = strings.find(id);
    if (it == strings.end())
        return id;
    const std::string& text = it->second;
    // "$$ACTION_quick_use_1$$": the key bound to the action.
    if (text.find("$$ACTION_") == std::string::npos)
        return text;
    std::string out;
    std::size_t pos = 0;
    while (pos < text.size())
    {
        const std::size_t b = text.find("$$ACTION_", pos);
        const std::size_t e = b == std::string::npos ? std::string::npos : text.find("$$", b + 9);
        if (b == std::string::npos || e == std::string::npos)
        {
            out += text.substr(pos);
            break;
        }
        out += text.substr(pos, b - pos);
        const std::string action = text.substr(b + 9, e - b - 9);
        std::string key = actionKey ? actionKey(action) : std::string();
        out += key.empty() ? "?" : key;
        pos = e + 2;
    }
    return out;
}

bool StringTable::Has(const std::string& id) const { return strings.count(id) != 0; }

// --- ColorDefs ---------------------------------------------------------------------------------

void ColorDefs::Load(const FileSystem& fs)
{
    colors.clear();
    std::string text;
    if (!fs.read("configs/ui/color_defs.xml", text))
        return;
    std::unique_ptr<XmlNode> root = ParseXml(text);
    if (!root)
        return;
    for (const auto& c : root->children)
    {
        if (c->name != "color")
            continue;
        const std::string* name = c->Attribute("name");
        if (!name)
            continue;
        auto channel = [&](const char* a, unsigned def) {
            const std::string* v = c->Attribute(a);
            return v ? static_cast<unsigned>(std::atoi(v->c_str())) & 0xFF : def;
        };
        colors[*name] = ColorArgb(channel("a", 255), channel("r", 255), channel("g", 255), channel("b", 255));
    }
}

bool ColorDefs::Find(const std::string& name, Color& out) const
{
    auto it = colors.find(name);
    if (it == colors.end())
        return false;
    out = it->second;
    return true;
}

// --- Context -----------------------------------------------------------------------------------

Context::Context() { gContext = this; }

Context::~Context()
{
    if (gContext == this)
        gContext = nullptr;
}

Context& UI() { return *gContext; }
bool HasUI() { return gContext != nullptr; }

void Context::Load(const FileSystem& inFs, float inScreenWidth, float inScreenHeight)
{
    gContext = this;
    fs = inFs;
    screenWidth = inScreenWidth;
    screenHeight = inScreenHeight;
    widescreen = screenHeight > 0.0f && screenWidth / screenHeight > 4.0f / 3.0f + 0.01f;
    textures.Load(fs);
    fonts.Load(fs, screenHeight);
    strings.Load(fs);
    colors.Load(fs);
    for (const std::string& w : fonts.Warnings())
        Warn(w);
}

void Context::PushScissor(const Rect& r)
{
    Rect clipped = r;
    Rect current;
    if (CurrentScissor(current))
    {
        clipped.x1 = std::max(clipped.x1, current.x1);
        clipped.y1 = std::max(clipped.y1, current.y1);
        clipped.x2 = std::min(clipped.x2, current.x2);
        clipped.y2 = std::min(clipped.y2, current.y2);
    }
    clipped.x1 = std::max(0.0f, clipped.x1);
    clipped.y1 = std::max(0.0f, clipped.y1);
    clipped.x2 = std::min(kBaseWidth, std::max(clipped.x1, clipped.x2));
    clipped.y2 = std::min(kBaseHeight, std::max(clipped.y1, clipped.y2));
    scissors.push_back(clipped);
}

void Context::PopScissor()
{
    if (!scissors.empty())
        scissors.pop_back();
}

bool Context::CurrentScissor(Rect& out) const
{
    if (scissors.empty())
        return false;
    out = scissors.back();
    return true;
}

void Context::AddQuad(DrawQuad quad)
{
    Rect scissor;
    if (CurrentScissor(scissor))
    {
        if (!quad.screen.Intersects(scissor))
            return;
        quad.scissor = scissor;
        quad.clipped = true;
    }
    draw.quads.push_back(std::move(quad));
}

bool Context::LoadXml(XmlReader& xml, const std::string& file, const std::string& folder) const
{
    return xml.Load(fs.read, folder, file, widescreen);
}

const Font* Context::FontByName(const std::string& xmlName)
{
    if (xmlName.empty())
        return nullptr;
    if (const Font* f = fonts.Get(xmlName))
        return f;
    Warn("unknown font \"" + xmlName + "\"");
    return fonts.Default();
}

void Context::Warn(const std::string& message)
{
    if (std::find(warnings.begin(), warnings.end(), message) == warnings.end())
        warnings.push_back(message);
}
} // namespace noolith::ui

namespace noolith::ui
{
void OptionsManager::RegisterItem(Window* item, const std::string& group)
{
    std::vector<Window*>& items = groups[group];
    if (std::find(items.begin(), items.end(), item) == items.end())
        items.push_back(item);
}

void OptionsManager::UnregisterItem(Window* item)
{
    for (auto& [name, items] : groups)
        items.erase(std::remove(items.begin(), items.end(), item), items.end());
}

void OptionsManager::SetCurrentValues(const std::string& group)
{
    auto it = groups.find(group);
    if (it == groups.end())
        return;
    for (Window* w : std::vector<Window*>(it->second))
        w->SetCurrentOptValue();
}

void OptionsManager::SaveBackupValues(const std::string& group)
{
    auto it = groups.find(group);
    if (it == groups.end())
        return;
    for (Window* w : std::vector<Window*>(it->second))
        w->SaveBackUpOptValue();
}

void OptionsManager::SaveValues(const std::string& group)
{
    auto it = groups.find(group);
    if (it == groups.end())
        return;
    for (Window* w : std::vector<Window*>(it->second))
        if (w->IsChangedOptValue())
            w->SaveOptValue();
}

void OptionsManager::UndoGroup(const std::string& group)
{
    auto it = groups.find(group);
    if (it == groups.end())
        return;
    for (Window* w : std::vector<Window*>(it->second))
        w->UndoOptValue();
}

void OptionsManager::SendMessage2Group(const std::string& group, const std::string& message)
{
    auto it = groups.find(group);
    if (it == groups.end())
        return;
    for (Window* w : std::vector<Window*>(it->second))
        w->OnOptionsMessage(message);
}

bool OptionsManager::IsGroupChanged(const std::string& group) const
{
    auto it = groups.find(group);
    if (it == groups.end())
        return false;
    for (const Window* w : it->second)
        if (w->IsChangedOptValue())
            return true;
    return false;
}
} // namespace noolith::ui
