#include "NoolithData/Ui/UiXml.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>

namespace noolith::ui
{
namespace
{
std::string Trim(const std::string& s)
{
    const auto a = s.find_first_not_of(" \t\r\n");
    if (a == std::string::npos)
        return {};
    const auto b = s.find_last_not_of(" \t\r\n");
    return s.substr(a, b - a + 1);
}

void AppendUtf8(std::string& out, unsigned long cp)
{
    if (cp < 0x80)
        out += static_cast<char>(cp);
    else if (cp < 0x800)
    {
        out += static_cast<char>(0xC0 | (cp >> 6));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
    else if (cp < 0x10000)
    {
        out += static_cast<char>(0xE0 | (cp >> 12));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
    else
    {
        out += static_cast<char>(0xF0 | (cp >> 18));
        out += static_cast<char>(0x80 | ((cp >> 12) & 0x3F));
        out += static_cast<char>(0x80 | ((cp >> 6) & 0x3F));
        out += static_cast<char>(0x80 | (cp & 0x3F));
    }
}

std::string DecodeEntities(const std::string& s)
{
    if (s.find('&') == std::string::npos)
        return s;
    std::string out;
    out.reserve(s.size());
    for (std::size_t i = 0; i < s.size();)
    {
        if (s[i] != '&')
        {
            out += s[i++];
            continue;
        }
        const auto end = s.find(';', i);
        if (end == std::string::npos || end - i > 10)
        {
            out += s[i++];
            continue;
        }
        const std::string name = s.substr(i + 1, end - i - 1);
        if (name == "lt")
            out += '<';
        else if (name == "gt")
            out += '>';
        else if (name == "amp")
            out += '&';
        else if (name == "quot")
            out += '"';
        else if (name == "apos")
            out += '\'';
        else if (!name.empty() && name[0] == '#')
        {
            const bool hex = name.size() > 1 && (name[1] == 'x' || name[1] == 'X');
            AppendUtf8(out, std::strtoul(name.c_str() + (hex ? 2 : 1), nullptr, hex ? 16 : 10));
        }
        else
        {
            out += s.substr(i, end - i + 1);
        }
        i = end + 1;
    }
    return out;
}

class Parser
{
public:
    explicit Parser(const std::string& t) : text(t) {}

    std::unique_ptr<XmlNode> Document()
    {
        std::unique_ptr<XmlNode> first;
        while (SkipMisc())
        {
            if (At("<"))
            {
                std::unique_ptr<XmlNode> element = Element();
                if (!element)
                    break;
                if (!first)
                    first = std::move(element);
            }
            else
            {
                ++pos; // stray text outside the root
            }
        }
        return first;
    }

private:
    bool At(const char* s) const { return text.compare(pos, std::char_traits<char>::length(s), s) == 0; }

    // Skips whitespace, comments, declarations and doctype; false at the end.
    bool SkipMisc()
    {
        while (pos < text.size())
        {
            if (std::isspace(static_cast<unsigned char>(text[pos])))
            {
                ++pos;
            }
            else if (At("<!--"))
            {
                const auto end = text.find("-->", pos + 4);
                pos = end == std::string::npos ? text.size() : end + 3;
            }
            else if (At("<?") || At("<!"))
            {
                const auto end = text.find('>', pos);
                pos = end == std::string::npos ? text.size() : end + 1;
            }
            else
            {
                return true;
            }
        }
        return false;
    }

    std::string Name()
    {
        const std::size_t start = pos;
        while (pos < text.size())
        {
            const unsigned char c = static_cast<unsigned char>(text[pos]);
            if (std::isspace(c) || c == '>' || c == '/' || c == '=' || c == '<')
                break;
            ++pos;
        }
        return text.substr(start, pos - start);
    }

    void SkipSpace()
    {
        while (pos < text.size() && std::isspace(static_cast<unsigned char>(text[pos])))
            ++pos;
    }

    std::unique_ptr<XmlNode> Element()
    {
        ++pos; // '<'
        auto node = std::make_unique<XmlNode>();
        node->name = Name();
        if (node->name.empty())
        {
            pos = text.size();
            return nullptr;
        }
        // attributes
        while (true)
        {
            SkipSpace();
            if (pos >= text.size())
                return node;
            if (At("/>"))
            {
                pos += 2;
                return node;
            }
            if (text[pos] == '>')
            {
                ++pos;
                break;
            }
            const std::string attribute = Name();
            if (attribute.empty())
            {
                ++pos;
                continue;
            }
            SkipSpace();
            std::string value;
            if (pos < text.size() && text[pos] == '=')
            {
                ++pos;
                SkipSpace();
                if (pos < text.size() && (text[pos] == '"' || text[pos] == '\''))
                {
                    const char quote = text[pos++];
                    const auto end = text.find(quote, pos);
                    value = text.substr(pos, end == std::string::npos ? std::string::npos : end - pos);
                    pos = end == std::string::npos ? text.size() : end + 1;
                }
                else
                {
                    value = Name();
                }
            }
            node->attributes.emplace_back(attribute, DecodeEntities(value));
        }
        // content
        std::string content;
        while (pos < text.size())
        {
            if (At("</"))
            {
                const auto end = text.find('>', pos);
                pos = end == std::string::npos ? text.size() : end + 1;
                break;
            }
            if (At("<!--"))
            {
                const auto end = text.find("-->", pos + 4);
                pos = end == std::string::npos ? text.size() : end + 3;
            }
            else if (At("<![CDATA["))
            {
                const auto end = text.find("]]>", pos + 9);
                content += text.substr(pos + 9, end == std::string::npos ? std::string::npos : end - pos - 9);
                pos = end == std::string::npos ? text.size() : end + 3;
            }
            else if (At("<?"))
            {
                const auto end = text.find('>', pos);
                pos = end == std::string::npos ? text.size() : end + 1;
            }
            else if (text[pos] == '<')
            {
                std::unique_ptr<XmlNode> child = Element();
                if (!child)
                    break;
                node->children.push_back(std::move(child));
            }
            else
            {
                content += text[pos++];
            }
        }
        node->text = DecodeEntities(Trim(content));
        return node;
    }

    const std::string& text;
    std::size_t pos = 0;
};

std::string Slashes(std::string path)
{
    std::replace(path.begin(), path.end(), '\\', '/');
    return path;
}

bool HasExtension(const std::string& file)
{
    const auto dot = file.rfind('.');
    const auto slash = file.find_last_of("/\\");
    return dot != std::string::npos && (slash == std::string::npos || dot > slash);
}

// Replaces "#include "path"" lines with that file's text (paths relative to configs), as
// XMLDocument::Load does, the included file's own includes too.
std::string ResolveIncludes(const std::string& text, const XmlReadFileFn& read, bool widescreen, int depth)
{
    if (text.find("#include") == std::string::npos || depth > 8)
        return text;
    std::string out;
    std::size_t start = 0;
    while (start < text.size())
    {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos)
            end = text.size();
        const std::string line = text.substr(start, end - start);
        const std::string trimmed = Trim(line);
        if (trimmed.rfind("#include", 0) == 0)
        {
            const auto q1 = trimmed.find('"');
            const auto q2 = q1 == std::string::npos ? std::string::npos : trimmed.find('"', q1 + 1);
            if (q2 != std::string::npos)
            {
                std::string file = Slashes(trimmed.substr(q1 + 1, q2 - q1 - 1));
                const auto exists = [&](const std::string& p) {
                    std::string t;
                    return read("configs/" + p, t);
                };
                // The folder/name split: the "_16" rule applies to the UI folder's files.
                const auto slash = file.rfind('/');
                const std::string folder = slash == std::string::npos ? "" : file.substr(0, slash);
                const std::string name = slash == std::string::npos ? file : file.substr(slash + 1);
                const std::string corrected = CorrectXmlName(name, widescreen && folder == "ui", [&](const std::string& n) {
                    return exists(folder.empty() ? n : folder + "/" + n);
                });
                std::string included;
                if (read("configs/" + (folder.empty() ? corrected : folder + "/" + corrected), included))
                    out += ResolveIncludes(included, read, widescreen, depth + 1);
                out += '\n';
            }
        }
        else
        {
            out += line;
            out += '\n';
        }
        start = end + 1;
    }
    return out;
}
} // namespace

const std::string* XmlNode::Attribute(const std::string& attribute) const
{
    for (const auto& [n, v] : attributes)
        if (n == attribute)
            return &v;
    return nullptr;
}

const XmlNode* XmlNode::Child(const std::string& childName, int index) const
{
    int seen = 0;
    for (const auto& c : children)
        if (c->name == childName && seen++ == index)
            return c.get();
    return nullptr;
}

int XmlNode::ChildCount(const std::string& childName) const
{
    int n = 0;
    for (const auto& c : children)
        if (c->name == childName)
            ++n;
    return n;
}

std::unique_ptr<XmlNode> ParseXml(const std::string& text)
{
    // Skip a UTF-8 BOM.
    if (text.size() >= 3 && static_cast<unsigned char>(text[0]) == 0xEF && static_cast<unsigned char>(text[1]) == 0xBB &&
        static_cast<unsigned char>(text[2]) == 0xBF)
        return Parser(text.substr(3)).Document();
    return Parser(text).Document();
}

std::string CorrectXmlName(const std::string& file, bool widescreen, const std::function<bool(const std::string&)>& exists)
{
    std::string name = file;
    if (!HasExtension(name))
        name += ".xml";
    if (widescreen)
    {
        const auto dot = name.rfind('.');
        const std::string wide = name.substr(0, dot) + "_16" + name.substr(dot);
        if (exists(wide))
            return wide;
    }
    return name;
}

XmlReader::XmlReader() = default;
XmlReader::~XmlReader() = default;

bool XmlReader::Load(const XmlReadFileFn& read, const std::string& folder, const std::string& file, bool widescreen)
{
    const std::string dir = "configs/" + Slashes(folder) + "/";
    const std::string name = CorrectXmlName(Slashes(file), widescreen, [&](const std::string& n) {
        std::string t;
        return read(dir + n, t);
    });
    std::string text;
    if (!read(dir + name, text))
        return false;
    fileName = name;
    root = ParseXml(ResolveIncludes(text, read, widescreen, 0));
    localRoot = root.get();
    return root != nullptr;
}

bool XmlReader::LoadText(const std::string& text)
{
    root = ParseXml(text);
    localRoot = root.get();
    return root != nullptr;
}

const XmlNode* XmlReader::Root() const { return root.get(); }
const XmlNode* XmlReader::LocalRoot() const { return localRoot; }
void XmlReader::SetLocalRoot(const XmlNode* node) { localRoot = node ? node : root.get(); }

const XmlNode* XmlReader::NavigateToNode(const XmlNode* from, const std::string& path, int index) const
{
    const XmlNode* node = from;
    if (!node)
        return nullptr;
    if (path.empty())
        return node;
    std::size_t start = 0;
    while (node)
    {
        const auto colon = path.find(':', start);
        const std::string part = path.substr(start, colon == std::string::npos ? std::string::npos : colon - start);
        const bool last = colon == std::string::npos;
        node = node->Child(part, last ? index : 0);
        if (last)
            break;
        start = colon + 1;
    }
    return node;
}

const XmlNode* XmlReader::NavigateToNode(const std::string& path, int index) const
{
    return NavigateToNode(localRoot, path, index);
}

bool XmlReader::NodeExist(const std::string& path, int index) const { return NavigateToNode(path, index) != nullptr; }

int XmlReader::GetNodesNum(const std::string& path, int index, const std::string& tag) const
{
    return GetNodesNum(NavigateToNode(path, index), tag);
}

int XmlReader::GetNodesNum(const XmlNode* node, const std::string& tag) const
{
    return node ? node->ChildCount(tag) : 0;
}

std::string XmlReader::Read(const std::string& path, int index, const std::string& defaultValue) const
{
    return Read(NavigateToNode(path, index), defaultValue);
}

std::string XmlReader::Read(const XmlNode* node, const std::string& defaultValue) const
{
    return node ? node->text : defaultValue;
}

float XmlReader::ReadFlt(const std::string& path, int index, float defaultValue) const
{
    return ReadFlt(NavigateToNode(path, index), defaultValue);
}

float XmlReader::ReadFlt(const XmlNode* node, float defaultValue) const
{
    return node && !node->text.empty() ? static_cast<float>(std::atof(node->text.c_str())) : defaultValue;
}

int XmlReader::ReadInt(const std::string& path, int index, int defaultValue) const
{
    const XmlNode* node = NavigateToNode(path, index);
    return node && !node->text.empty() ? std::atoi(node->text.c_str()) : defaultValue;
}

std::string XmlReader::ReadAttrib(const std::string& path, int index, const std::string& attribute, const std::string& defaultValue) const
{
    return ReadAttrib(NavigateToNode(path, index), attribute, defaultValue);
}

std::string XmlReader::ReadAttrib(const XmlNode* node, const std::string& attribute, const std::string& defaultValue) const
{
    const std::string* value = node ? node->Attribute(attribute) : nullptr;
    return value ? *value : defaultValue;
}

float XmlReader::ReadAttribFlt(const std::string& path, int index, const std::string& attribute, float defaultValue) const
{
    return ReadAttribFlt(NavigateToNode(path, index), attribute, defaultValue);
}

float XmlReader::ReadAttribFlt(const XmlNode* node, const std::string& attribute, float defaultValue) const
{
    const std::string* value = node ? node->Attribute(attribute) : nullptr;
    return value && !value->empty() ? static_cast<float>(std::atof(value->c_str())) : defaultValue;
}

int XmlReader::ReadAttribInt(const std::string& path, int index, const std::string& attribute, int defaultValue) const
{
    return ReadAttribInt(NavigateToNode(path, index), attribute, defaultValue);
}

int XmlReader::ReadAttribInt(const XmlNode* node, const std::string& attribute, int defaultValue) const
{
    const std::string* value = node ? node->Attribute(attribute) : nullptr;
    return value && !value->empty() ? std::atoi(value->c_str()) : defaultValue;
}
} // namespace noolith::ui
