#include "NoolithData/Game/Dialog.h"

#include "NoolithData/Ini.h"
#include "NoolithData/Ui/UiXml.h"

#include <algorithm>
#include <cctype>
#include <cstdlib>

namespace noolith::game
{
namespace
{
std::string TrimText(const std::string& s)
{
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a])))
        ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1])))
        --b;
    return s.substr(a, b - a);
}

/** The files a system.ltx line names ("a, b, c"), without ".xml". */
std::vector<std::string> ListedFiles(const Ini& system, const char* section, const char* line)
{
    std::vector<std::string> files;
    if (const std::string* names = system.ReadString(section, line))
        for (uint32_t i = 0, n = ItemCount(*names); i < n; ++i)
        {
            const std::string name = TrimText(GetItem(*names, i));
            if (!name.empty())
                files.push_back(name);
        }
    return files;
}

ui::XmlReadFileFn ConfigsReader(const std::function<bool(const std::string&, std::string&)>& read)
{
    return [&read](const std::string& path, std::string& text) {
        const std::string prefix = "configs/";
        return read(path.rfind(prefix, 0) == 0 ? path.substr(prefix.size()) : path, text);
    };
}

std::string DialogChildText(const ui::XmlNode& node, const char* name)
{
    const ui::XmlNode* child = node.Child(name);
    return child ? child->text : std::string();
}

int DialogChildInt(const ui::XmlNode& node, const char* name, int fallback)
{
    const ui::XmlNode* child = node.Child(name);
    return child && !child->text.empty() ? std::atoi(child->text.c_str()) : fallback;
}

/** LoadSequence: every child of that name's text, in file order. */
void LoadSequence(const ui::XmlNode& node, const char* name, std::vector<std::string>& out)
{
    out.clear();
    for (const auto& child : node.children)
        if (child->name == name)
            out.push_back(child->text);
}

/** CDialogScriptHelper::Load. */
void LoadScript(const ui::XmlNode& node, DialogScript& script)
{
    LoadSequence(node, "precondition", script.preconditions);
    LoadSequence(node, "action", script.actions);
    LoadSequence(node, "has_info", script.hasInfo);
    LoadSequence(node, "dont_has_info", script.dontHasInfo);
    LoadSequence(node, "give_info", script.giveInfo);
    LoadSequence(node, "disable_info", script.disableInfo);
}

/** CDialogScriptHelper::Precondition (the two speakers' form): the info portions, then every function. */
bool Holds(const DialogScript& script, DialogHost& host, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
    const std::string& phrase, const std::string& next)
{
    for (const std::string& info : script.hasInfo)
        if (!host.HasInfo(info))
            return false;
    for (const std::string& info : script.dontHasInfo)
        if (host.HasInfo(info))
            return false;
    for (const std::string& function : script.preconditions)
    {
        if (function.empty())
            continue;
        if (!host.Precondition(function, speaker1, speaker2, dialog, phrase, next))
            return false;
    }
    return true;
}

/** CDialogScriptHelper::Action (the two speakers' form): the info portions first, then the functions. */
void Act(const DialogScript& script, DialogHost& host, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
    const std::string& phrase)
{
    for (const std::string& info : script.giveInfo)
        host.TransferInfo(info, true);
    for (const std::string& info : script.disableInfo)
        host.TransferInfo(info, false);
    for (const std::string& function : script.actions)
        if (!function.empty())
            host.Action(function, speaker1, speaker2, dialog, phrase);
}

/** CPhraseDialog::AddPhrase (from the file): the phrase, then the ones linked from it. */
void AddPhraseFromXml(DialogData& data, const std::map<std::string, const ui::XmlNode*>& nodes, const ui::XmlNode& node,
    const std::string& phraseId, const std::string& previousId, DialogHost& host)
{
    Phrase* phrase = data.AddPhrase(DialogChildText(node, "text").c_str(), phraseId.c_str(), previousId.c_str(),
        DialogChildInt(node, "goodwill", kNoGoodwill));
    if (!phrase)
        return; // there already: only the link was added
    phrase->finalizer = DialogChildInt(node, "is_final", 0) == 1;
    phrase->scriptTextId = DialogChildText(node, "script_text");
    LoadScript(node, phrase->script);
    for (const auto& child : node.children)
    {
        if (child->name != "next")
            continue;
        const std::string nextId = TrimText(child->text);
        const auto it = nodes.find(nextId);
        if (it == nodes.end())
        {
            host.Error("dialog " + data.id + ": phrase " + phraseId + " leads to phrase " + nextId + ", which isn't there");
            continue;
        }
        AddPhraseFromXml(data, nodes, *it->second, nextId, phraseId, host);
    }
}
} // namespace

bool InfoPortionLibrary::Load(const Ini& system, const ReadFileFn& read)
{
    portions.clear();
    byId.clear();
    const ui::XmlReadFileFn xmlRead = ConfigsReader(read);
    for (const std::string& file : ListedFiles(system, "info_portions", "files"))
    {
        ui::XmlReader xml;
        if (!xml.Load(xmlRead, "gameplay", file, false) || !xml.Root())
            continue;
        for (const auto& node : xml.Root()->children)
        {
            if (node->name != "info_portion")
                continue;
            const std::string* id = node->Attribute("id");
            if (!id || id->empty() || byId.count(*id))
                continue;
            InfoPortion portion;
            portion.id = *id;
            // CInfoPortion::load_shared
            LoadSequence(*node, "dialog", portion.dialogs);
            LoadSequence(*node, "disable", portion.disables);
            LoadSequence(*node, "article", portion.articles);
            LoadSequence(*node, "article_disable", portion.articlesDisable);
            LoadSequence(*node, "task", portion.tasks);
            LoadSequence(*node, "action", portion.actions);
            byId[portion.id] = portions.size();
            portions.push_back(std::move(portion));
        }
    }
    return !portions.empty();
}

const InfoPortion* InfoPortionLibrary::Find(const std::string& id) const
{
    const auto it = byId.find(id);
    return it != byId.end() ? &portions[it->second] : nullptr;
}

Phrase* DialogData::AddPhrase(const char* text, const char* phraseId, const char* previousId, int goodwillLevel)
{
    const std::string key = phraseId ? phraseId : "";
    Phrase* added = nullptr;
    if (!byId.count(key))
    {
        auto phrase = std::make_unique<Phrase>();
        phrase->id = key;
        phrase->text = text ? text : "";
        phrase->goodwill = goodwillLevel;
        added = phrase.get();
        byId[key] = phrases.size();
        phrases.push_back(std::move(phrase));
    }
    if (previousId && *previousId)
        if (Phrase* previous = Find(previousId))
            if (std::find(previous->next.begin(), previous->next.end(), key) == previous->next.end())
                previous->next.push_back(key);
    return added;
}

Phrase* DialogData::Find(const std::string& phraseId)
{
    const auto it = byId.find(phraseId);
    return it != byId.end() ? phrases[it->second].get() : nullptr;
}

const Phrase* DialogData::Find(const std::string& phraseId) const
{
    const auto it = byId.find(phraseId);
    return it != byId.end() ? phrases[it->second].get() : nullptr;
}

struct DialogLibrary::File
{
    ui::XmlReader xml;
    std::vector<const ui::XmlNode*> dialogs;
};

DialogLibrary::DialogLibrary() = default;
DialogLibrary::~DialogLibrary() = default;

bool DialogLibrary::Load(const Ini& system, const ReadFileFn& read)
{
    files.clear();
    index.clear();
    order.clear();
    built.clear();
    const ui::XmlReadFileFn xmlRead = ConfigsReader(read);
    for (const std::string& name : ListedFiles(system, "dialogs", "files"))
    {
        auto file = std::make_unique<File>();
        if (!file->xml.Load(xmlRead, "gameplay", name, false) || !file->xml.Root())
            continue;
        for (const auto& node : file->xml.Root()->children)
        {
            if (node->name != "dialog")
                continue;
            const std::string* id = node->Attribute("id");
            if (id && !id->empty() && !index.count(*id))
            {
                index[*id] = Entry{files.size(), file->dialogs.size()};
                order.push_back(*id);
            }
            file->dialogs.push_back(node.get());
        }
        files.push_back(std::move(file));
    }
    return !index.empty();
}

bool DialogLibrary::Has(const std::string& id) const
{
    return index.count(id) != 0;
}

std::vector<std::string> DialogLibrary::Ids() const
{
    return order;
}

void DialogLibrary::Reset()
{
    built.clear();
}

std::shared_ptr<DialogData> DialogLibrary::Get(const std::string& id, DialogHost& host)
{
    const auto done = built.find(id);
    if (done != built.end())
        return done->second;
    const auto entry = index.find(id);
    if (entry == index.end())
        return nullptr;
    const ui::XmlNode& node = *files[entry->second.file]->dialogs[entry->second.node];

    auto data = std::make_shared<DialogData>();
    data->id = id;
    if (const std::string* priority = node.Attribute("priority"))
        data->priority = std::atoi(priority->c_str());
    data->caption = DialogChildText(node, "caption");
    LoadScript(node, data->script);
    built[id] = data;

    const ui::XmlNode* list = node.Child("phrase_list");
    if (!list)
    {
        // No phrases in the file: the scripts add them.
        const std::string function = DialogChildText(node, "init_func");
        if (function.empty())
            host.Error("dialog " + id + " has neither phrases nor an init function");
        else
            host.InitDialog(function, *data);
        return data;
    }
    std::map<std::string, const ui::XmlNode*> nodes;
    for (const auto& child : list->children)
        if (child->name == "phrase")
            if (const std::string* phraseId = child->Attribute("id"))
                nodes.emplace(*phraseId, child.get()); // the first with an id, as NavigateToNodeWithAttribute finds it
    const auto start = nodes.find("0");
    if (start == nodes.end())
    {
        host.Error("dialog " + id + " has no phrase 0");
        return data;
    }
    AddPhraseFromXml(*data, nodes, *start->second, "0", "", host);
    return data;
}

PhraseDialog::PhraseDialog(std::shared_ptr<DialogData> inData) : data(std::move(inData)) {}

bool PhraseDialog::Precondition(DialogHost& host, uint16_t speaker1, uint16_t speaker2) const
{
    return Holds(data->script, host, speaker1, speaker2, data->id, "", "");
}

void PhraseDialog::Init(uint16_t firstSpeaker, uint16_t secondSpeaker)
{
    first = firstSpeaker;
    second = secondSpeaker;
    saidPhrase.clear();
    phraseList.clear();
    if (const Phrase* start = data->Find("0"))
        phraseList.push_back(start);
    finished = false;
    firstIsSpeaking = true;
}

bool PhraseDialog::SayPhrase(DialogHost& host, const std::string& phraseId)
{
    saidPhrase = phraseId;
    const bool firstWasSpeaking = firstIsSpeaking;
    firstIsSpeaking = !firstIsSpeaking;
    // The one saying the phrase, then the one hearing it.
    const uint16_t speaker = firstWasSpeaking ? first : second;
    const uint16_t listener = firstWasSpeaking ? second : first;

    phraseList.clear();
    const Phrase* said = data->Find(phraseId);
    if (!said)
    {
        host.Error("dialog " + data->id + " has no phrase " + phraseId);
        finished = true;
        return false;
    }
    // Keeps the dialog's data through the actions (one may end the talk and with it this dialog).
    const std::shared_ptr<DialogData> keep = data;
    Act(said->script, host, speaker, listener, keep->id, phraseId);

    if (said->next.empty())
    {
        finished = true;
        return false;
    }
    // What the listener can answer with now.
    std::vector<const Phrase*> answers;
    for (const std::string& nextId : said->next)
    {
        const Phrase* next = keep->Find(nextId);
        if (next && Holds(next->script, host, listener, speaker, keep->id, phraseId, nextId))
            answers.push_back(next);
    }
    if (answers.empty())
    {
        // X-Ray stops the game here ("No available phrase to say"); the dialog just ends.
        host.Error("No available phrase to say, dialog[" + keep->id + "] after phrase " + phraseId);
        finished = true;
        return false;
    }
    std::stable_sort(answers.begin(), answers.end(), [](const Phrase* a, const Phrase* b) { return a->goodwill > b->goodwill; });
    phraseList = std::move(answers);
    finished = false;
    return true;
}

std::string PhraseDialog::PhraseText(DialogHost& host, const std::string& phraseId, uint16_t actor) const
{
    const Phrase* phrase = data->Find(phraseId);
    if (!phrase)
        return std::string();
    if (!phrase->scriptTextId.empty())
        return host.PhraseText(phrase->scriptTextId, first == actor ? second : first, data->id, phraseId);
    if (phrase->script.scriptText.empty())
        return phrase->text;
    return host.ScriptText(phrase->script.scriptText, first, second, data->id, phraseId);
}

std::string PhraseDialog::Caption(DialogHost& host, uint16_t actor) const
{
    return !data->caption.empty() ? data->caption : PhraseText(host, "0", actor);
}

bool PhraseDialog::AllIsDummy() const
{
    for (const Phrase* phrase : phraseList)
        if (!phrase->IsDummy())
            return false;
    return true;
}

Talk::Talk(DialogLibrary& inLibrary, DialogHost& inHost) : library(inLibrary), host(inHost) {}

void Talk::AddAnswer(const std::string& text, uint16_t speaker)
{
    if (text.empty())
        return; // nothing is shown for an empty phrase
    Answer answer;
    answer.text = text;
    answer.speaker = speaker;
    answer.actor = speaker == actor;
    answers.push_back(std::move(answer));
}

void Talk::AddIconedMessage(const std::string& caption, const std::string& text, const std::string& texture,
    const float textureRect[4], const std::string& templateName)
{
    if (!active)
        return;
    Answer message;
    message.text = text;
    message.iconed = true;
    message.caption = caption;
    message.texture = texture;
    message.templateName = templateName.empty() ? "iconed_answer_item" : templateName;
    if (textureRect)
        std::copy(textureRect, textureRect + 4, message.textureRect);
    answers.push_back(std::move(message));
}

void Talk::AddAvailable(std::vector<std::shared_ptr<PhraseDialog>>& list, std::vector<std::string>& checked, const std::string& id,
    uint16_t owner, uint16_t other)
{
    // CPhraseDialogManager::AddAvailableDialog
    if (id.empty() || std::find(checked.begin(), checked.end(), id) != checked.end())
        return;
    checked.push_back(id);
    std::shared_ptr<DialogData> data = library.Get(id, host);
    if (!data)
    {
        host.Error("there is no dialog " + id);
        return;
    }
    if (!data->Find("0"))
        return;
    auto dialog = std::make_shared<PhraseDialog>(std::move(data));
    if (dialog->Precondition(host, owner, other))
        list.push_back(std::move(dialog));
}

void Talk::UpdateAvailable(bool forActor)
{
    std::vector<std::string> checked;
    if (forActor)
    {
        // CActor::UpdateAvailableDialogs
        std::vector<std::shared_ptr<PhraseDialog>> list;
        for (const std::string& id : host.ActorInfoDialogs())
            AddAvailable(list, checked, id, actor, partner);
        for (const std::string& id : partnerActorDialogs)
            AddAvailable(list, checked, id, actor, partner);
        std::stable_sort(list.begin(), list.end(),
            [](const std::shared_ptr<PhraseDialog>& a, const std::shared_ptr<PhraseDialog>& b) { return a->Priority() > b->Priority(); });
        actorAvailable = std::move(list);
    }
    else
    {
        // CAI_PhraseDialogManager::UpdateAvailableDialogs
        std::vector<std::shared_ptr<PhraseDialog>> list;
        AddAvailable(list, checked, partnerStartDialog, partner, actor);
        AddAvailable(list, checked, "hello_dialog", partner, actor);
        std::stable_sort(list.begin(), list.end(),
            [](const std::shared_ptr<PhraseDialog>& a, const std::shared_ptr<PhraseDialog>& b) { return a->Priority() > b->Priority(); });
        partnerAvailable = std::move(list);
    }
}

void Talk::Start(uint16_t actorId, uint16_t partnerId, const std::string& startDialog, std::vector<std::string> actorDialogs)
{
    Stop();
    active = true;
    actor = actorId;
    partner = partnerId;
    partnerStartDialog = startDialog;
    partnerActorDialogs = std::move(actorDialogs);
    answers.clear();

    // CUITalkWnd::InitOthersStartDialog: the person speaks first.
    UpdateAvailable(false);
    if (active && !partnerAvailable.empty())
    {
        const std::shared_ptr<PhraseDialog> dialog = partnerAvailable.front();
        current = dialog;
        dialog->Init(partner, actor);
        AddAnswer(dialog->PhraseText(host, "0", actor), partner);
        dialog->SayPhrase(host, "0");
        if (!active)
            return;
        if (dialog->IsFinished())
            current.reset(); // to choosing a topic
    }
    if (!active)
        return;
    needUpdate = true;
    Update();
}

void Talk::Stop()
{
    active = false;
    needUpdate = false;
    current.reset();
    questions.clear();
    actorAvailable.clear();
    partnerAvailable.clear();
}

void Talk::Update()
{
    if (active && needUpdate)
        UpdateQuestions(0);
}

void Talk::PartnerAnswers()
{
    // CAI_PhraseDialogManager::AnswerPhrase
    const std::shared_ptr<PhraseDialog> dialog = current;
    if (!dialog || dialog->IsFinished() || dialog->PhraseList().empty())
        return;
    const std::vector<const Phrase*>& list = dialog->PhraseList();
    const int attitude = host.Attitude(actor, partner);
    // (sic) The goodwill compared is always the last phrase's (the rudest): the first phrase if
    // the attitude reaches it, else the last; then any phrase when the two have the same goodwill.
    int number = static_cast<int>(list.size()) - 1;
    const int goodwill = list[static_cast<size_t>(number)]->goodwill;
    if (attitude >= goodwill)
        number = 0;
    if (goodwill == list[static_cast<size_t>(number)]->goodwill)
        number = host.Random(static_cast<int>(list.size()));
    number = std::clamp(number, 0, static_cast<int>(list.size()) - 1);
    const std::string phraseId = list[static_cast<size_t>(number)]->id;
    AddAnswer(dialog->PhraseText(host, phraseId, actor), partner);
    dialog->SayPhrase(host, phraseId);
}

void Talk::Say(const std::string& phraseId)
{
    // CUITalkWnd::SayPhrase: the actor says it, the person answers by themselves.
    const std::shared_ptr<PhraseDialog> dialog = current;
    if (!dialog)
        return;
    AddAnswer(dialog->PhraseText(host, phraseId, actor), actor);
    const bool goesOn = dialog->SayPhrase(host, phraseId);
    if (!active)
        return; // an action ended the talk
    if (goesOn)
        PartnerAnswers();
    if (!active)
        return;
    if (current == dialog && dialog->IsFinished())
        current.reset();
}

bool Talk::Ask(const std::string& questionId)
{
    if (!active || needUpdate)
        return false; // the questions shown are stale (a quick double click)
    const auto asked = std::find_if(questions.begin(), questions.end(), [&](const Question& q) { return q.id == questionId; });
    if (asked == questions.end())
        return false;
    std::string phraseId = questionId;
    if (TopicMode())
    {
        const auto topic = std::find_if(actorAvailable.begin(), actorAvailable.end(),
            [&](const std::shared_ptr<PhraseDialog>& d) { return d->Id() == questionId; });
        if (topic == actorAvailable.end())
            return false;
        current = *topic;
        current->Init(actor, partner);
        phraseId = "0";
    }
    Say(phraseId);
    if (active)
        needUpdate = true;
    return true;
}

void Talk::UpdateQuestions(int depth)
{
    // CUITalkWnd::UpdateQuestions
    questions.clear();
    if (!current)
    {
        UpdateAvailable(true);
        if (!active)
            return;
        int number = 0;
        for (const std::shared_ptr<PhraseDialog>& dialog : actorAvailable)
        {
            const Phrase* start = dialog->Data().Find("0");
            std::string text = dialog->Caption(host, actor);
            if (!text.empty())
                questions.push_back(Question{dialog->Id(), std::move(text), number, start && start->finalizer});
            ++number;
        }
    }
    else if (current->CurrentSpeaker() == actor)
    {
        // Only phrases with nothing to show: one is said without asking the player.
        if (!current->PhraseList().empty() && current->AllIsDummy())
        {
            const std::vector<const Phrase*>& list = current->PhraseList();
            const int pick = std::clamp(host.Random(static_cast<int>(list.size())), 0, static_cast<int>(list.size()) - 1);
            const std::string phraseId = list[static_cast<size_t>(pick)]->id;
            Say(phraseId);
            if (!active)
                return;
        }
        if (current && !current->AllIsDummy())
        {
            int number = 0;
            for (const Phrase* phrase : current->PhraseList())
            {
                std::string text = current->PhraseText(host, phrase->id, actor);
                if (!text.empty())
                    questions.push_back(Question{phrase->id, std::move(text), number, phrase->finalizer});
                ++number;
            }
        }
        else if (depth < 64 && (!current || !current->PhraseList().empty()))
        {
            UpdateQuestions(depth + 1);
            return;
        }
    }
    needUpdate = false;
}
} // namespace noolith::game
