#pragma once

// X-Ray's UI XML files as CUIXml reads them (OpenXRay xrCore/XML/XMLDocument + xrUICore's CUIXml):
// a small XML reader, "a:b:c" node paths with an index on the last name, attributes with defaults,
// #include lines, and the widescreen "_16.xml" variant. Plain C++, no Unreal.

#include "NoolithData/Export.h"

#include <functional>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace noolith::ui
{
// One element: its name, attributes in file order, text (the element's own character data,
// trimmed) and child elements in file order.
struct XmlNode
{
    std::string name;
    std::vector<std::pair<std::string, std::string>> attributes;
    std::string text;
    std::vector<std::unique_ptr<XmlNode>> children;

    NOOLITH_DATA_API const std::string* Attribute(const std::string& attribute) const;
    NOOLITH_DATA_API const XmlNode* Child(const std::string& childName, int index = 0) const;
    NOOLITH_DATA_API int ChildCount(const std::string& childName) const;
};

// Parses XML text into a tree (the root element). Comments, declarations and entities are handled;
// errors give the part parsed so far. #include "file" lines are not resolved here (see XmlReader).
NOOLITH_DATA_API std::unique_ptr<XmlNode> ParseXml(const std::string& text);

// Reads a file's text (UTF-8); false if there is none. Paths are relative to the game data root,
// with '/' or '\\' ("configs/ui/ui_mm_main.xml").
using XmlReadFileFn = std::function<bool(const std::string& path, std::string& text)>;

/**
 * CUIXml: a loaded UI XML file. Paths name nodes from the local root, "a:b:c" meaning child a of
 * the root, its child b, its child c; the index picks among same-named children at the last step.
 * Attributes come back as text, numbers or defaults when missing, as ReadAttrib / ReadAttribFlt do.
 */
class XmlReader
{
public:
    NOOLITH_DATA_API XmlReader();
    NOOLITH_DATA_API ~XmlReader();

    /**
     * Loads "configs/<folder>/<file>" (folder "ui" for the UI files), as CUIXml::Load: ".xml" is
     * added when missing, and on a widescreen display "<file>_16.xml" is used when it exists.
     * #include "ui\\file.xml" lines bring in that file (relative to configs). False if not found.
     */
    NOOLITH_DATA_API bool Load(const XmlReadFileFn& read, const std::string& folder, const std::string& file, bool widescreen);

    /** Parses text directly (tests). */
    NOOLITH_DATA_API bool LoadText(const std::string& text);

    NOOLITH_DATA_API const XmlNode* Root() const;
    NOOLITH_DATA_API const XmlNode* LocalRoot() const;
    NOOLITH_DATA_API void SetLocalRoot(const XmlNode* node);

    /** The node at path (from the local root), or nullptr. An empty path is the local root. */
    NOOLITH_DATA_API const XmlNode* NavigateToNode(const std::string& path, int index = 0) const;
    NOOLITH_DATA_API const XmlNode* NavigateToNode(const XmlNode* from, const std::string& path, int index = 0) const;

    NOOLITH_DATA_API bool NodeExist(const std::string& path, int index = 0) const;
    NOOLITH_DATA_API int GetNodesNum(const std::string& path, int index, const std::string& tag) const;
    NOOLITH_DATA_API int GetNodesNum(const XmlNode* node, const std::string& tag) const;

    NOOLITH_DATA_API std::string Read(const std::string& path, int index, const std::string& defaultValue) const;
    NOOLITH_DATA_API std::string Read(const XmlNode* node, const std::string& defaultValue) const;
    NOOLITH_DATA_API float ReadFlt(const std::string& path, int index, float defaultValue) const;
    NOOLITH_DATA_API float ReadFlt(const XmlNode* node, float defaultValue) const;
    NOOLITH_DATA_API int ReadInt(const std::string& path, int index, int defaultValue) const;

    NOOLITH_DATA_API std::string ReadAttrib(const std::string& path, int index, const std::string& attribute, const std::string& defaultValue = "") const;
    NOOLITH_DATA_API std::string ReadAttrib(const XmlNode* node, const std::string& attribute, const std::string& defaultValue = "") const;
    NOOLITH_DATA_API float ReadAttribFlt(const std::string& path, int index, const std::string& attribute, float defaultValue = 0.0f) const;
    NOOLITH_DATA_API float ReadAttribFlt(const XmlNode* node, const std::string& attribute, float defaultValue = 0.0f) const;
    NOOLITH_DATA_API int ReadAttribInt(const std::string& path, int index, const std::string& attribute, int defaultValue = 0) const;
    NOOLITH_DATA_API int ReadAttribInt(const XmlNode* node, const std::string& attribute, int defaultValue = 0) const;

    const std::string& FileName() const { return fileName; }

private:
    std::unique_ptr<XmlNode> root;
    const XmlNode* localRoot = nullptr;
    std::string fileName;
};

// The file name CUIXml would load: "name.xml", or "name_16.xml" on a widescreen display when
// that file exists (exists tells).
NOOLITH_DATA_API std::string CorrectXmlName(const std::string& file, bool widescreen, const std::function<bool(const std::string&)>& exists);
} // namespace noolith::ui
