#pragma once

// The UI core's shared parts, the counterpart of OpenXRay's UICore (xrUICore/ui_base) with its
// texture descriptions (CUITextureMaster), fonts (CFontManager, CGameFont), string table and
// colour definitions: the resources every window draws with, the cursor, the clock, and the draw
// list the front end renders. Plain C++, no Unreal.
//
// Coordinates: the games' UI is laid out in a 1024x768 space stretched over the whole screen
// (UI_BASE_WIDTH x UI_BASE_HEIGHT); the front end scales the draw list to pixels.

#include "NoolithData/Export.h"
#include "NoolithData/Ui/UiXml.h"

#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class Console; // NoolithData/Console.h
}

namespace noolith::ui
{
class Window;

constexpr float kBaseWidth = 1024.0f;
constexpr float kBaseHeight = 768.0f;

struct Vec2
{
    float x = 0.0f;
    float y = 0.0f;
    Vec2() = default;
    Vec2(float ix, float iy) : x(ix), y(iy) {}
    Vec2& set(float ix, float iy)
    {
        x = ix;
        y = iy;
        return *this;
    }
};

struct Rect
{
    float x1 = 0.0f, y1 = 0.0f, x2 = 0.0f, y2 = 0.0f;
    Rect() = default;
    Rect(float ix1, float iy1, float ix2, float iy2) : x1(ix1), y1(iy1), x2(ix2), y2(iy2) {}
    Rect& set(float ix1, float iy1, float ix2, float iy2)
    {
        x1 = ix1;
        y1 = iy1;
        x2 = ix2;
        y2 = iy2;
        return *this;
    }
    float Width() const { return x2 - x1; }
    float Height() const { return y2 - y1; }
    bool In(float x, float y) const { return x >= x1 && x <= x2 && y >= y1 && y <= y2; }
    bool In(const Vec2& p) const { return In(p.x, p.y); }
    bool Intersects(const Rect& o) const { return !(o.x1 > x2 || o.x2 < x1 || o.y1 > y2 || o.y2 < y1); }
};

// A colour as X-Ray keeps it: 0xAARRGGBB.
using Color = std::uint32_t;
constexpr Color ColorArgb(unsigned a, unsigned r, unsigned g, unsigned b)
{
    return (a << 24) | (r << 16) | (g << 8) | b;
}
constexpr unsigned ColorA(Color c) { return (c >> 24) & 0xFF; }
constexpr unsigned ColorR(Color c) { return (c >> 16) & 0xFF; }
constexpr unsigned ColorG(Color c) { return (c >> 8) & 0xFF; }
constexpr unsigned ColorB(Color c) { return c & 0xFF; }
constexpr Color kWhite = 0xFFFFFFFF;

// File access rooted at a game's converted data ("configs/ui/x.xml", "textures/ui/x.ini").
struct FileSystem
{
    std::function<bool(const std::string& path, std::string& text)> read;
    std::function<std::vector<std::string>(const std::string& folder, const std::string& mask)> list; // names only
};

// A file system on disk under a root folder.
NOOLITH_DATA_API FileSystem DiskFileSystem(const std::string& root);

/** A texture description entry: a named rectangle (texels) of a texture file. */
struct TextureInfo
{
    std::string file; // "ui\ui_common" (relative to textures, no extension)
    Rect rect;        // texels
};

/** CUITextureMaster: the ids of the files in configs/ui/textures_descr. */
class TextureMaster
{
public:
    NOOLITH_DATA_API void Load(const FileSystem& fs);
    /** The entry for an id, or nullptr: the name is then a texture file itself. */
    NOOLITH_DATA_API const TextureInfo* Find(const std::string& id) const;
    std::size_t Count() const { return textures.size(); }

private:
    std::map<std::string, TextureInfo> textures;
};

/** CGameFont: a bitmap font, its glyphs in a texture (textures/ui/<name>.dds with <name>.ini). */
class Font
{
public:
    struct Glyph
    {
        float x = 0.0f, y = 0.0f, width = 0.0f; // texels; the height is the font's
    };

    std::string name;     // "graffiti22"
    std::string texture;  // "ui\ui_font_graff_22_1024"
    float height = 0.0f;  // texels
    float scale = 1.0f;   // glyph texels to UI units (see FontManager)
    float interval = 1.0f; // CGameFont::vInterval.x: the step to the next glyph, as a share of its width
    bool multibyte = false;
    std::vector<Glyph> glyphs; // 256 (by Windows-1251 code) or 65536

    /** Width of a UTF-8 string in UI units. */
    NOOLITH_DATA_API float Width(const std::string& utf8) const;
    float Height() const { return height * scale; }
    /** Glyph of a code (Windows-1251 or 16-bit), or nullptr. */
    NOOLITH_DATA_API const Glyph* GetGlyph(unsigned code) const;
    /** The text's glyph codes, from UTF-8. */
    NOOLITH_DATA_API std::vector<unsigned> Codes(const std::string& utf8) const;
};

/** CFontManager: the fonts of configs/fonts.ltx by their XML names (arial_14, graffiti22, ...). */
class FontManager
{
public:
    /** Loads the fonts for a screen height (picks texture800 / texture / texture1600 as X-Ray). */
    NOOLITH_DATA_API void Load(const FileSystem& fs, float screenHeight);
    /** The font by its XML name ("letterica18"), or nullptr. */
    NOOLITH_DATA_API const Font* Get(const std::string& xmlName) const;
    NOOLITH_DATA_API const Font* Default() const; // letterica16, or any
    const std::vector<std::string>& Warnings() const { return warnings; }

private:
    std::map<std::string, std::shared_ptr<Font>> fonts;
    std::vector<std::string> warnings;
};

/** CStringTable: the files in configs/text/<language>, the language from configs/localization.ltx. */
class StringTable
{
public:
    NOOLITH_DATA_API void Load(const FileSystem& fs, const std::string& language = "");
    /** translate(id): the string for an id, or the id itself when there's none. */
    NOOLITH_DATA_API std::string Translate(const std::string& id) const;
    NOOLITH_DATA_API bool Has(const std::string& id) const;
    const std::string& Language() const { return language; }
    std::size_t Count() const { return strings.size(); }
    /** The key bound to an action ("quick_use_1" -> "F1"), for the $$ACTION_<name>$$ in texts (CStringTable::ParseLine). */
    std::function<std::string(const std::string& action)> actionKey;

private:
    std::map<std::string, std::string> strings;
    std::string language;
};

/** configs/ui/color_defs.xml: colours by name. */
class ColorDefs
{
public:
    NOOLITH_DATA_API void Load(const FileSystem& fs);
    NOOLITH_DATA_API bool Find(const std::string& name, Color& out) const;

private:
    std::map<std::string, Color> colors;
};

/**
 * CUIOptionsManager: the controls that show console settings (<options_item entry group>), by
 * group, so a dialog can read them all (SetCurrentValues), keep what they had (SaveBackupValues),
 * write them back (SaveValues) or put them back (UndoGroup).
 */
class OptionsManager
{
public:
    NOOLITH_DATA_API void RegisterItem(Window* item, const std::string& group);
    NOOLITH_DATA_API void UnregisterItem(Window* item);
    NOOLITH_DATA_API void SetCurrentValues(const std::string& group);
    NOOLITH_DATA_API void SaveBackupValues(const std::string& group);
    NOOLITH_DATA_API void SaveValues(const std::string& group);
    NOOLITH_DATA_API void UndoGroup(const std::string& group);
    NOOLITH_DATA_API void SendMessage2Group(const std::string& group, const std::string& message);
    NOOLITH_DATA_API bool IsGroupChanged(const std::string& group) const;
    void OptionsPostAccept() { restartFlags = 0; }
    bool NeedVidRestart() const { return (restartFlags & 1) != 0; }
    bool NeedSystemRestart() const { return (restartFlags & 8) != 0; }

private:
    std::map<std::string, std::vector<Window*>> groups;
    unsigned restartFlags = 0;
};

/** One textured quad of the draw list, in UI units with texels for the texture. */
struct DrawQuad
{
    std::string texture; // "ui\ui_common" (relative to textures, no extension); fonts are textures too
    Rect screen;         // UI units (1024x768 space)
    Rect texels;         // the texture rectangle in texels; the front end divides by the texture size
    Color color = kWhite;
    bool additive = false; // hud\add-alpha
    Rect scissor;          // UI units; the whole screen when not clipped
    bool clipped = false;
    int turn = 0;          // quarter turns clockwise of the texture in the rectangle (a vertical list's icons)
    float angle = 0.0f;    // radians clockwise, the rectangle turned about its centre (a map's heading arrow)
};

/** What a frame draws, back to front. */
struct DrawList
{
    std::vector<DrawQuad> quads;
    void Clear() { quads.clear(); }
};

/**
 * The context the windows share: resources, the cursor and clock the host sets each frame, and
 * the draw list and sounds the windows produce. One per script engine.
 */
class Context
{
public:
    NOOLITH_DATA_API Context();
    NOOLITH_DATA_API ~Context();

    /** Loads everything from a game's converted data. */
    NOOLITH_DATA_API void Load(const FileSystem& fs, float screenWidth, float screenHeight);

    FileSystem fs;
    noolith::Console* console = nullptr; // the host's console variables (the options items read and write them)
    OptionsManager options;
    TextureMaster textures;
    FontManager fonts;
    StringTable strings;
    ColorDefs colors;
    bool widescreen = false;
    float screenWidth = kBaseWidth;
    float screenHeight = kBaseHeight;

    // Set by the host each frame.
    std::uint32_t timeMs = 0;       // continual time (animations, double clicks)
    Vec2 cursor;                    // UI units
    bool cursorVisible = true;
    bool mouseDown[3] = {false, false, false};
    float viewFov = 90.0f;          // the camera's horizontal field of view in degrees (the crosshair's spread)

    // Produced by the windows.
    DrawList draw;
    std::function<void(const std::string& sound)> playSound; // "ui\ui_btn_click" (sound path, no extension)
    /** The main menu's music (menu_sound of ui_mm_main.xml: "music\menu", sound paths without extension), for
     *  the host to play, one after another, while the menu is up; random picks them in any order. */
    std::vector<std::string> menuMusic;
    bool menuMusicRandom = false;
    /** The size of a texture in texels when the host knows it (0,0 when not): for statics drawn at
     *  their texture's own size without a description entry. */
    std::function<Vec2(const std::string& texture)> textureSize;

    /** Scissor stack (UI units), as UI().PushScissor / PopScissor. */
    NOOLITH_DATA_API void PushScissor(const Rect& r);
    NOOLITH_DATA_API void PopScissor();
    NOOLITH_DATA_API bool CurrentScissor(Rect& out) const;

    /** Adds a quad clipped by the current scissor. */
    NOOLITH_DATA_API void AddQuad(DrawQuad quad);

    /** The XML reader for a UI file ("ui_mm_main.xml"), with the widescreen variant rule. */
    NOOLITH_DATA_API bool LoadXml(XmlReader& xml, const std::string& file, const std::string& folder = "ui") const;

    /** The font for an XML name, with a warning (once) for an unknown one. */
    NOOLITH_DATA_API const Font* FontByName(const std::string& xmlName);
    NOOLITH_DATA_API void Warn(const std::string& message);
    const std::vector<std::string>& Warnings() const { return warnings; }

private:
    std::vector<Rect> scissors;
    std::vector<std::string> warnings;
};

/** The current context (set by Context's constructor; the windows use it as X-Ray uses UI()). */
NOOLITH_DATA_API Context& UI();
NOOLITH_DATA_API bool HasUI();
} // namespace noolith::ui
