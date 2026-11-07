#pragma once

#include "CoreMinimal.h"

struct lua_State;

NOOLITHSCRIPT_API DECLARE_LOG_CATEGORY_EXTERN(LogNoolithScript, Log, All);

namespace noolith::script
{
class Engine;
class GameObject;
} // namespace noolith::script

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

	/** Unreal space (cm) <-> X-Ray space (metres: x right, y up, z forward). */
	static void ToXray(const FVector& V, float Out[3], float Scale = 0.01f);

private:
	friend class FNoolithScriptHost;
	FString DataDir;
	TUniquePtr<class FNoolithScriptHost> Host;
	TUniquePtr<noolith::script::Engine> Engine;
	bool bGameStarted = false;
};
