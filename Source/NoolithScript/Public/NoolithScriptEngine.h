#pragma once

#include "CoreMinimal.h"

struct lua_State;

NOOLITHSCRIPT_API DECLARE_LOG_CATEGORY_EXTERN(LogNoolithScript, Log, All);

namespace noolith::script
{
class Engine;
class GameObject;
} // namespace noolith::script

namespace noolith::ui
{
struct DrawList;
} // namespace noolith::ui

namespace noolith::game
{
class PlayerHud;
} // namespace noolith::game

/** What the player did this frame, for the stamina (X-Ray's mstate_real). */
struct FNoolithActorMotion
{
	bool bMoving = false;
	bool bRunning = true; // X-Ray's normal pace (walk held: false)
	bool bSprinting = false;
	bool bJumped = false;
};

/** The player's state, for the character (how it may move) and the front end. */
struct FNoolithActorStatus
{
	float Health = 1.0f;
	float Power = 1.0f;
	float Radiation = 0.0f;
	float Weight = 0.0f;
	float MaxWeight = 60.0f;
	bool bCantWalk = false;   // out of breath, or carrying far too much
	bool bCantSprint = false;
	bool bDead = false;
};

/** A level object as the scripts see it (game_object); made by FNoolithScriptEngine::SpawnObject. */
using FNoolithScriptObject = noolith::script::GameObject;

/** The player's view, for device() (Unreal space). */
struct FNoolithScriptView
{
	FVector Position = FVector::ZeroVector;
	FRotator Rotation = FRotator::ZeroRotator;
	/** Horizontal, in degrees, as Unreal's cameras have it (device().fov is X-Ray's vertical one). */
	float Fov = 90.0f;
	FIntPoint ViewportSize = FIntPoint(1920, 1080);
};

/**
 * The game's scripts running as in X-Ray (Private/Core: the port of OpenXRay's xrScriptEngine and
 * of the engine's script exports, on LuaJIT and luabind):
 *  - every gamedata\scripts\<name>.script is a namespace, loaded the first time anything uses it;
 *  - Start() runs X-Ray's script start: _g.script, the class registrators (class_registrator,
 *    game_registrator), the clsid table, the common scripts;
 *  - a game starts as in X-Ray (StartGame): alife() and the server objects' script classes (so far
 *    the actor's se_actor), then the start_game_callback;
 *  - level objects bind to their scripts (the actor to bind_stalker's actor_binder) and run them
 *    every frame (SpawnObject, UpdateObject);
 *  - the engine functions not ported yet come from the game's own list of them (lua_help.script)
 *    as placeholders that report their names when the scripts use them (GetMissingApi).
 */
class NOOLITHSCRIPT_API FNoolithScriptEngine
{
public:
	/** GameDataDir: a converted game's folder (with scripts\ and configs\ inside it). */
	explicit FNoolithScriptEngine(const FString& GameDataDir);
	~FNoolithScriptEngine();

	FNoolithScriptEngine(const FNoolithScriptEngine&) = delete;
	FNoolithScriptEngine& operator=(const FNoolithScriptEngine&) = delete;

	lua_State* GetState() const;
	const FString& GetDataDir() const { return DataDir; }

	/** X-Ray's start of the scripts (CAI_Space::SetupScriptEngine). False if a part failed (see the log). */
	bool Start();
	bool IsStarted() const;

	/**
	 * A new game: alife() made, the function alife.ltx names for a game's start called
	 * (start_game_callback), the actor's server object (se_actor) made and registered.
	 */
	bool StartGame(FString& OutError);
	bool HasStartedGame() const { return bGameStarted; }

	bool LoadGlobalNamespace();
	bool ProcessFile(const FString& Name, bool bWarnIfMissing = true);
	bool NamespaceLoaded(const FString& Name);
	bool ScriptExists(const FString& Name) const;
	TArray<FString> GetScriptNames() const;

	/** Compiles a script inside its namespace without running it. */
	bool CompileScript(const FString& Name, FString& OutError);
	/** Runs a script's top level in its namespace (even if it ran already). */
	bool RunScript(const FString& Name, FString& OutError);
	/** Runs a piece of Lua (a statement, or an expression whose values are returned in OutResults). */
	bool RunString(const FString& Code, FString& OutError, TArray<FString>* OutResults = nullptr);
	/** Calls a function by its full name ("_G.start_game_callback"). */
	bool CallFunction(const FString& Name, FString& OutError);

	/** The engine functions the scripts used that aren't ported yet, in the order first used. */
	TArray<FString> GetMissingApi() const;
	/**
	 * The A-Life simulator's objects (the server entities a new game made from all.spawn and the
	 * ones the scripts created): counts by class, the spawn data that didn't decode to its end,
	 * the engine classes not ported. Empty before a game starts.
	 */
	FString GetALifeReport() const;
	/** One A-Life object by its id, or by its name; empty if there's none. */
	FString DescribeALifeObject(const FString& IdOrName) const;

	// --- The game's UI (NoolithData/Ui, drawn by the Noolith module) ---------------------------

	/**
	 * "main_menu on" / "main_menu off": shows the game's own main menu (the scripts' main_menu
	 * class on CMainMenu) or hides it. False if it couldn't be made (no MAIN_MNU class).
	 */
	bool ShowMainMenu(bool bShow);
	bool IsMainMenuActive() const;
	/** A console command as the scripts run them ("main_menu on", "start server(...)", ...). */
	void ExecuteConsole(const FString& Command);

	/**
	 * A frame of the UI: TimeMs is continual time (the menu's animations run while the game is
	 * paused). The frame's draw list is GetUiDrawList, in the games' 1024x768 space.
	 */
	void UiFrame(uint32 TimeMs);
	const noolith::ui::DrawList* GetUiDrawList() const;
	/** True when an open dialog wants the mouse cursor. */
	bool UiNeedsCursor() const;
	/** The main menu's music tracks (sound paths without extension), in the order to play them; empty for none. */
	TArray<FString> GetMenuMusic(bool& bOutRandom) const;

	/** Input to the open dialogs; positions in UI units (1024x768). Mouse buttons 0 left, 1 right, 2 middle. */
	bool UiMouseMove(float X, float Y);
	bool UiMouseButton(int32 Button, bool bDown);
	bool UiMouseWheel(float Delta);
	/** Keys as DirectInput codes (DIK_ESCAPE = 1, ...; FNoolithScriptEngine::DikFromKeyName). */
	bool UiKey(int32 Dik, bool bDown);
	bool UiKeyHold(int32 Dik);
	bool UiTextInput(const FString& Text);
	/** The DIK code of a key name ("ESCAPE", "DIK_ESCAPE", "kESCAPE"), or 0. */
	static int32 DikFromKeyName(const FString& Name);

	// --- The player and the game's own HUD, inventory and PDA (NoolithData/Game, Ui/UiGame) ------

	/**
	 * The player (inventory, condition, money), kept for this game across levels and script
	 * restarts. A new game's actor (the actor's specific_character supplies) when there's none yet.
	 */
	bool HasActor() const;
	/** A new game: the player as the game starts them (its starting supplies and money). */
	void NewGameActor();
	/** The player for a saved game (JSON from GetActorJson); false if it couldn't be read. */
	bool SetActorJson(const FString& Json);
	FString GetActorJson() const;
	/** A frame of the player: where they are (Unreal space, yaw in degrees) and what they do. */
	void UpdateActor(float DeltaSeconds, const FVector& Position, float YawDegrees, const FNoolithActorMotion& Motion);
	FNoolithActorStatus GetActorStatus() const;
	/** The first-person hands and the item in them (X-Ray's player_hud), kept with the actor; the front end shows them. */
	noolith::game::PlayerHud* GetPlayerHud() const;

	/** The HUD over the level (with the inventory and PDA its keys open): on while a level is played. */
	void SetGameUiActive(bool bActive);
	bool IsGameUiActive() const;
	/** A key in the game (DIK code): the inventory, PDA, quick slots, weapon slots. True if the UI took it. */
	bool GameUiKey(int32 Dik, bool bDown);
	/** The inventory or PDA is open (the game's own input stops, the cursor shows). */
	bool IsGameDialogOpen() const;
	/** Closes the game's dialogs (the main menu opening over them). */
	void CloseGameDialogs();
	/** Items the player threw out (their sections), for the world to place; emptied by the call. */
	TArray<FString> TakeDroppedItems();

	/** This game's saved games ($game_saves$): <project>/Saved/Noolith/Saves/<game>, e.g. .../cop_original. */
	FString GetSavesDir() const;
	/** The game's clock as the scripts have it (X-Ray's game time: ms since 1 January of year 1). */
	uint64 GetGameTime() const;

	/**
	 * The console commands the engine doesn't answer itself ("start server(all/single/alife/new)
	 * client(localhost)", "quit", "disconnect", "load_last_save", ...): true if handled.
	 */
	TFunction<bool(const FString& Command)> ConsoleHandler;
	/** A UI sound to play ("ui\ui_btn_click": a sound path without extension). */
	TFunction<void(const FString& Sound)> UiSoundHandler;
	/** The size in texels of a UI texture ("ui\ui_common"), when the front end knows it. */
	TFunction<bool(const FString& Texture, float& Width, float& Height)> UiTextureSize;

	/** The level the objects are on (level.name()). */
	void SetLevelName(const FString& Level);

	/**
	 * A frame of the game: its clock (time_global(), device().time_delta and the binders' update)
	 * moves on by DeltaSeconds, the world's DeltaTime (dilated; no frames while it's paused).
	 */
	void Advance(float DeltaSeconds);

	/**
	 * A level object comes in: bound to its section's script_binding (CScriptBinder), its binder's
	 * reload, reinit and net_spawn run. Position and direction in Unreal space (cm). Null if the id
	 * is taken, or if the script refused to spawn it (it's destroyed then, as in X-Ray).
	 */
	FNoolithScriptObject* SpawnObject(uint16 Id, const FString& Name, const FString& Section, const FVector& Position, const FVector& Direction);
	/** A frame of the object: its binder's update, by the time of the last Advance. */
	void UpdateObject(FNoolithScriptObject* Object, const FVector& Position, const FVector& Direction);
	/** The object goes (its binder's net_destroy first); the pointer is gone after this. */
	void DestroyObject(FNoolithScriptObject* Object);
	/** The object's script is running (it has one, and no error stopped it). */
	bool IsObjectRunning(const FNoolithScriptObject* Object) const;

	/** Where print() and log() go; the log when unset. */
	TFunction<void(const FString&)> PrintHandler;
	/** The game's time of day (seconds since midnight) for game.get_game_time(); 9:00 when unset. */
	TFunction<float()> TimeOfDay;
	/** The player's view for device(); none when unset. */
	TFunction<bool(FNoolithScriptView& View)> Camera;
	/** level.set_weather(name, now): the weather by name, at once (bNow) or blended on. False if there's none by that name. */
	TFunction<bool(const FString& Name, bool bNow)> WeatherHandler;
	/** level.get_weather(): the current weather's name. */
	TFunction<FString()> WeatherNameGetter;
	/** level.enable_input() / disable_input(): the player's controls. */
	TFunction<void(bool bEnabled)> InputHandler;
	/** level.add_pp_effector(file, id, loop) / remove_pp_effector(id): a post-process effector; File empty when removed. */
	TFunction<void(int32 Id, const FString& File, bool bLoop)> PostEffectHandler;

	/** Unreal space (cm) <-> X-Ray space (metres: x right, y up, z forward). */
	static void ToXray(const FVector& V, float Out[3], float Scale = 0.01f);

private:
	friend class FNoolithScriptHost;
	FString DataDir;
	TUniquePtr<class FNoolithScriptHost> Host;
	TUniquePtr<noolith::script::Engine> Engine;
	bool bGameStarted = false;
};
