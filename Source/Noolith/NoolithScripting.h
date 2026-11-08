#pragma once

#include "CoreMinimal.h"
#include "NoolithScriptEngine.h"
#include "Subsystems/WorldSubsystem.h"
#include "NoolithScripting.generated.h"

/**
 * The game's scripts (gamedata\scripts, run by NoolithScript the way X-Ray runs them), for the
 * selected game: made and started on first use (X-Ray's script start: _g.script, the class
 * registrators, the clsid table, the common scripts); made again when the game changes.
 *
 * When a level is built the scripts start a game on it (alife.ltx start_game_callback) and the
 * actor comes in bound to its script (bind_stalker's actor_binder), which then runs every frame.
 * One game world at a time runs them, and the engine goes with that world (the end of Play): the
 * next Play starts the scripts again.
 *
 * Console:
 *   noolith.Scripts 0/1         run the game's scripts at level load (1)
 *   noolith.ScriptLog 0/1       show what the scripts print (0)
 *   noolith.ScriptReport        the scripts' state and the engine functions they used that aren't ported yet
 *   noolith.Lua <code>          run Lua in the game's script engine ("noolith.Lua utils.to_str(1)")
 *   noolith.CheckScripts [run]  compile every script of the game (run: also run each one's top level)
 *   noolith.ResetScripts        start the script engine again (reloads every script)
 */
NOOLITH_API FNoolithScriptEngine* NoolithGetScripts(const FString& GameDataDir);

NOOLITH_API void NoolithResetScripts();

/** The level objects of a game world as the scripts see them (so far: the actor), run each frame. */
UCLASS()
class NOOLITH_API UNoolithScriptSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithScriptSubsystem* Get(const UWorld* World);

	/** A level is built and the player placed: a game starts on it and the actor's script runs. */
	void LevelStarted(const FString& LevelName);

	/**
	 * The script engine for this world's game, started (X-Ray's script start) but with no game on
	 * it yet: for the game's main menu. bNewGame starts the scripts afresh when a game ran on them.
	 * Null when the scripts are off, the game has none, or another world runs them.
	 */
	FNoolithScriptEngine* Acquire(bool bNewGame = false);

	/** The level is about to go (another is loaded): the game on it stops, its actor goes. */
	void LevelUnloading();

	/** "zaton: the actor's script is running" */
	FString Describe() const;

	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	/** The script engine this world's game runs on, if it's still the one running; else null. */
	FNoolithScriptEngine* GetEngine() const;

private:
	bool GetPlayer(FVector& Position, FVector& Direction) const;
	void Stop();
	/** level.enable_input / disable_input: the player's movement and look (the game's keys and the dialogs stay). */
	void SetPlayerInput(bool bEnabled);

	FNoolithScriptObject* Actor = nullptr;
	uint32 EngineGeneration = 0;
	FString Level;
	bool bInputDisabled = false;
};
