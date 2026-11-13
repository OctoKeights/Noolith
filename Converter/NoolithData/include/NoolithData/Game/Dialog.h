#pragma once
// X-Ray's dialogues (OpenXRay xrGame: CPhraseDialog, CPhrase, CDialogScriptHelper,
// CPhraseDialogManager, CAI_PhraseDialogManager, CActor's part and CUITalkWnd's conversation) and
// the info portions' data (CInfoPortion): the dialog files system.ltx's [dialogs] names, each
// dialog a graph of phrases with the conditions to say them and what saying them does, and a talk
// between the actor and one person as the talk window runs it. What the games' scripts and the
// game's state answer (conditions, actions, texts, info portions, attitude) comes through
// DialogHost. Plain C++, no Unreal, no Lua.
#include "NoolithData/Export.h"

#include <cstdint>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

namespace noolith
{
class Ini;
}

namespace noolith::game
{
constexpr uint16_t kNoSpeaker = 0xFFFF;
constexpr int kNoGoodwill = -10000; // a phrase without <goodwill>

/** CInfoPortion: what an info portion brings besides being known. */
struct InfoPortion
{
    std::string id;
    std::vector<std::string> dialogs;         // actor dialogs it opens
    std::vector<std::string> disables;        // info portions it takes away
    std::vector<std::string> tasks;           // Shadow of Chernobyl's tasks it gives
    std::vector<std::string> articles;        // encyclopedia and diary articles it adds
    std::vector<std::string> articlesDisable; // and takes away
    std::vector<std::string> actions;         // script functions run as it's received
};

/** The info portions of the files system.ltx's [info_portions] names (gameplay\). */
class InfoPortionLibrary
{
public:
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;
    /** read reads a file relative to the configs folder ("gameplay/info_portions.xml"). */
    NOOLITH_DATA_API bool Load(const Ini& system, const ReadFileFn& read);
    /** nullptr for one no file describes (the scripts give plenty of those: they are only known). */
    NOOLITH_DATA_API const InfoPortion* Find(const std::string& id) const;
    size_t Count() const { return portions.size(); }

private:
    std::vector<InfoPortion> portions;
    std::map<std::string, size_t> byId;
};

/** CDialogScriptHelper ("CPhraseScript" to the scripts): a phrase's or a dialog's conditions and actions. */
struct DialogScript
{
    std::vector<std::string> preconditions; // script functions, all must hold
    std::vector<std::string> actions;       // script functions run as the phrase is said
    std::vector<std::string> hasInfo, dontHasInfo;
    std::vector<std::string> giveInfo, disableInfo;
    std::string scriptText; // SetScriptText: a function giving the phrase's text

    void AddPrecondition(const char* s) { preconditions.emplace_back(s ? s : ""); }
    void AddAction(const char* s) { actions.emplace_back(s ? s : ""); }
    void AddHasInfo(const char* s) { hasInfo.emplace_back(s ? s : ""); }
    void AddDontHasInfo(const char* s) { dontHasInfo.emplace_back(s ? s : ""); }
    void AddGiveInfo(const char* s) { giveInfo.emplace_back(s ? s : ""); }
    void AddDisableInfo(const char* s) { disableInfo.emplace_back(s ? s : ""); }
    void SetScriptText(const char* s) { scriptText = s ? s : ""; }
};

/** CPhrase. */
struct Phrase
{
    std::string id;
    std::string text;         // a string table id, or the text itself
    std::string scriptTextId; // <script_text>: a function giving the text
    int goodwill = kNoGoodwill;
    bool finalizer = false;
    DialogScript script;
    std::vector<std::string> next; // the phrases the other speaker may answer with, in file order

    /** CPhrase::IsDummy: nothing to show (the player isn't asked: it is said by itself). */
    bool IsDummy() const { return text.empty() && scriptTextId.empty(); }
    DialogScript* GetPhraseScript() { return &script; }
};

/** SPhraseDialogData: a dialog as its file (or its init function) describes it. */
class DialogData
{
public:
    std::string id;
    std::string caption;
    int priority = 0;
    DialogScript script; // the conditions for the dialog to be offered at all

    /**
     * CPhraseDialog::AddPhrase: adds the phrase (nullptr if one with this id is there already:
     * the first stays) and, either way, the link from the previous phrase to it.
     */
    NOOLITH_DATA_API Phrase* AddPhrase(const char* text, const char* phraseId, const char* previousId, int goodwillLevel);
    NOOLITH_DATA_API Phrase* Find(const std::string& phraseId);
    NOOLITH_DATA_API const Phrase* Find(const std::string& phraseId) const;
    size_t PhraseCount() const { return phrases.size(); }
    const Phrase& PhraseAt(size_t index) const { return *phrases[index]; }

private:
    std::vector<std::unique_ptr<Phrase>> phrases;
    std::map<std::string, size_t> byId;
};

/** What a dialog asks of the game and its scripts. Speakers are object ids (kNoSpeaker: none). */
class DialogHost
{
public:
    virtual ~DialogHost() = default;
    /** The actor's info portions (CDialogScriptHelper checks and gives the actor's, whoever speaks). */
    virtual bool HasInfo(const std::string& info) = 0;
    virtual void TransferInfo(const std::string& info, bool give) = 0;
    /** A condition function(speaker1, speaker2, dialog, phrase, next). One that can't be found holds. */
    virtual bool Precondition(const std::string& function, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
        const std::string& phrase, const std::string& next) = 0;
    /** An action function(speaker1, speaker2, dialog, phrase). */
    virtual void Action(const std::string& function, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
        const std::string& phrase) = 0;
    /** A phrase's <script_text> function(speaker, dialog, phrase): speaker is the one who isn't the actor. */
    virtual std::string PhraseText(const std::string& function, uint16_t speaker, const std::string& dialog, const std::string& phrase) = 0;
    /** A phrase script's SetScriptText function(speaker1, speaker2, dialog, phrase). */
    virtual std::string ScriptText(const std::string& function, uint16_t speaker1, uint16_t speaker2, const std::string& dialog,
        const std::string& phrase) = 0;
    /** A dialog's <init_func>(dialog): the scripts add its phrases. */
    virtual void InitDialog(const std::string& function, DialogData& dialog) = 0;
    /** The dialogs the actor's known info portions open, in the order they became known. */
    virtual std::vector<std::string> ActorInfoDialogs() = 0;
    /** RELATION_REGISTRY().GetAttitude(from, to). */
    virtual int Attitude(uint16_t from, uint16_t to) = 0;
    /** 0..n-1. */
    virtual int Random(int n) = 0;
    /** Something X-Ray would stop on (a dialog without phrases, an unknown dialog). */
    virtual void Error(const std::string& message) { (void)message; }
};

/** The dialogs of the files system.ltx's [dialogs] names (gameplay\), each built on first use. */
class DialogLibrary
{
public:
    using ReadFileFn = std::function<bool(const std::string& path, std::string& text)>;
    NOOLITH_DATA_API DialogLibrary();
    NOOLITH_DATA_API ~DialogLibrary();
    /** read reads a file relative to the configs folder ("gameplay/dialogs.xml"). */
    NOOLITH_DATA_API bool Load(const Ini& system, const ReadFileFn& read);
    NOOLITH_DATA_API bool Has(const std::string& id) const;
    /**
     * CPhraseDialog::load_shared: the dialog, its phrases read from the file from phrase "0" on,
     * or added by its init function; kept from then on. nullptr if there is no such dialog.
     */
    NOOLITH_DATA_API std::shared_ptr<DialogData> Get(const std::string& id, DialogHost& host);
    /** Forgets the built dialogs (a new game: the init functions run again). */
    NOOLITH_DATA_API void Reset();
    NOOLITH_DATA_API std::vector<std::string> Ids() const;
    size_t Count() const { return index.size(); }

private:
    struct File;
    struct Entry
    {
        size_t file = 0;
        size_t node = 0;
    };
    std::vector<std::unique_ptr<File>> files;
    std::map<std::string, Entry> index;
    std::vector<std::string> order;
    std::map<std::string, std::shared_ptr<DialogData>> built;
};

/**
 * CPhraseDialog: a dialog between two speakers. The first speaker says phrase "0"; after each
 * phrase the other one speaks, choosing among the phrases linked from it whose conditions hold.
 */
class PhraseDialog
{
public:
    NOOLITH_DATA_API explicit PhraseDialog(std::shared_ptr<DialogData> data);
    const std::string& Id() const { return data->id; }
    DialogData& Data() { return *data; }
    int Priority() const { return data->priority; }
    /** The dialog's own conditions, for speaker1 offering it to speaker2. */
    NOOLITH_DATA_API bool Precondition(DialogHost& host, uint16_t speaker1, uint16_t speaker2) const;
    NOOLITH_DATA_API void Init(uint16_t firstSpeaker, uint16_t secondSpeaker);
    bool IsInited() const { return first != kNoSpeaker && second != kNoSpeaker; }
    /**
     * CPhraseDialog::SayPhrase: the current speaker says the phrase: its info portions are
     * given, its actions run, and the phrases the other may answer with are found (the highest
     * goodwill first). False once the dialog is over.
     */
    NOOLITH_DATA_API bool SayPhrase(DialogHost& host, const std::string& phraseId);
    /** GetPhraseText: the text as written (a string table id usually), or what its function gives. */
    NOOLITH_DATA_API std::string PhraseText(DialogHost& host, const std::string& phraseId, uint16_t actor) const;
    /** The caption, else phrase "0"'s text. */
    NOOLITH_DATA_API std::string Caption(DialogHost& host, uint16_t actor) const;
    const std::vector<const Phrase*>& PhraseList() const { return phraseList; }
    NOOLITH_DATA_API bool AllIsDummy() const;
    bool IsFinished() const { return finished; }
    uint16_t FirstSpeaker() const { return first; }
    uint16_t SecondSpeaker() const { return second; }
    uint16_t CurrentSpeaker() const { return firstIsSpeaking ? first : second; }
    const std::string& LastPhrase() const { return saidPhrase; }

private:
    std::shared_ptr<DialogData> data;
    std::string saidPhrase;
    std::vector<const Phrase*> phraseList;
    uint16_t first = kNoSpeaker, second = kNoSpeaker;
    bool firstIsSpeaking = true;
    bool finished = false;
};

/**
 * A talk between the actor and a person, as CUITalkWnd runs it with the two dialog managers: the
 * person opens with their start dialog; then the actor picks a topic among the dialogs open to
 * them (those their info portions open and the person's own actor dialogs) or, inside a dialog, a
 * phrase; the person answers by themselves.
 */
class Talk
{
public:
    struct Question
    {
        std::string id;   // a dialog's id in topic mode, else a phrase's
        std::string text; // a string table id usually: the window translates it
        int number = 0;
        bool finalizer = false;
    };
    struct Answer
    {
        std::string text;
        uint16_t speaker = kNoSpeaker;
        bool actor = false;
        // A message the scripts put into the talk (give_talk_message: an item or money changing
        // hands), drawn with its icon by the window's template instead of as someone's words.
        bool iconed = false;
        std::string caption, texture, templateName;
        float textureRect[4] = {0.0f, 0.0f, 0.0f, 0.0f}; // left, top, right, bottom; all 0: the texture's own
    };

    NOOLITH_DATA_API Talk(DialogLibrary& library, DialogHost& host);
    /**
     * CUITalkWnd::InitTalkDialog. startDialog: the person's (as the scripts set it, else their
     * character's; may be empty), tried before "hello_dialog". actorDialogs: their character's.
     */
    NOOLITH_DATA_API void Start(uint16_t actorId, uint16_t partnerId, const std::string& startDialog, std::vector<std::string> actorDialogs);
    NOOLITH_DATA_API void Stop();
    bool Active() const { return active; }
    uint16_t Actor() const { return actor; }
    uint16_t Partner() const { return partner; }
    /** The questions are found again at the next Update (an info portion changed, a phrase came). */
    void NeedUpdateQuestions() { needUpdate = true; }
    NOOLITH_DATA_API void Update();
    /** CUITalkWnd::AskQuestion: the actor picks a question by its id. False if it isn't offered. */
    NOOLITH_DATA_API bool Ask(const std::string& questionId);
    bool TopicMode() const { return !current; }
    const std::vector<Question>& Questions() const { return questions; }
    /** CUITalkWnd::AddIconedMessage; nothing when no talk is on. An empty template is "iconed_answer_item". */
    NOOLITH_DATA_API void AddIconedMessage(const std::string& caption, const std::string& text, const std::string& texture,
        const float textureRect[4], const std::string& templateName);
    /** Everything said since the talk started, in order. */
    const std::vector<Answer>& Answers() const { return answers; }
    /** The dialog being spoken, nullptr in topic mode. */
    const PhraseDialog* Current() const { return current.get(); }

private:
    void UpdateAvailable(bool forActor);
    void AddAvailable(std::vector<std::shared_ptr<PhraseDialog>>& list, std::vector<std::string>& checked, const std::string& id,
        uint16_t owner, uint16_t other);
    void Say(const std::string& phraseId);
    void PartnerAnswers();
    void UpdateQuestions(int depth);
    void AddAnswer(const std::string& text, uint16_t speaker);

    DialogLibrary& library;
    DialogHost& host;
    bool active = false;
    bool needUpdate = false;
    uint16_t actor = kNoSpeaker, partner = kNoSpeaker;
    std::string partnerStartDialog;
    std::vector<std::string> partnerActorDialogs;
    std::vector<std::shared_ptr<PhraseDialog>> actorAvailable, partnerAvailable;
    std::shared_ptr<PhraseDialog> current;
    std::vector<Question> questions;
    std::vector<Answer> answers;
};
} // namespace noolith::game
