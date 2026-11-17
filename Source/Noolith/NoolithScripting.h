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
 *   noolith.ALife 0/1           the people and monsters come from the game's A-Life simulation (1)
 *   noolith.ScriptLog 0/1       show what the scripts print (0)
 *   noolith.ScriptReport        the scripts' state and the engine functions they used that aren't ported yet
 *   noolith.ALifeReport         the simulation: its objects, squads, who's online, where the actor is
 *   noolith.Lua <code>          run Lua in the game's script engine ("noolith.Lua utils.to_str(1)")
 *   noolith.CheckScripts [run]  compile every script of the game (run: also run each one's top level)
 *   noolith.ResetScripts        start the script engine again (reloads every script)
 */
NOOLITH_API FNoolithScriptEngine* NoolithGetScripts(const FString& GameDataDir);

NOOLITH_API void NoolithResetScripts();

class ANoolithAnimatedModel;

/**
 * The level objects of a game world as the scripts see them, run each frame: the actor, and the
 * people and monsters of the game's A-Life simulation (all.spawn and the scripts' squads), which
 * come onto the level as their squads switch online around the player (alife.ltx switch_distance)
 * and leave it as they switch offline. Each is its model in its idle with its condition; when one
 * dies its squad and smart terrain hear of it.
 */
UCLASS()
class NOOLITH_API UNoolithScriptSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithScriptSubsystem* Get(const UWorld* World);

	/** A level of this game will have its people from the A-Life simulation (scripts and A-Life on, all.spawn there). */
	static bool WillRunALife(const FString& GameDataDir);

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

	/** The people and monsters of the simulation on the level now. */
	int32 NumALifeOnline() const { return ALifeModels.Num(); }

	/**
	 * The person or monster of the simulation the player looks at from close by, for the use key
	 * (X-Ray picks with the view's ray within the take distance; the models have no pick collision
	 * yet, so this takes the one nearest the view's line within reach). 0xFFFF if none.
	 */
	uint16 PersonInView(const FVector& Eye, const FVector& Direction, float Reach) const;

private:
	bool GetPlayer(FVector& Position, FVector& Direction) const;
	void Stop();
	/** A person or monster comes onto the level (its model) or leaves it. */
	void ApplyALifeSwitch(const FNoolithALifeSwitch& Switch);
	/** level.enable_input / disable_input: the player's movement and look (the game's keys and the dialogs stay). */
	void SetPlayerInput(bool bEnabled);

	/** The actor's object is on the level (the engine names it by its id, 0). */
	bool bActorSpawned = false;
	uint32 EngineGeneration = 0;
	FString Level;
	bool bALife = false;
	TMap<uint16, TWeakObjectPtr<ANoolithAnimatedModel>> ALifeModels;
	TArray<FNoolithALifeSwitch> PendingALife; // switches not shown yet
	TMap<uint16, uint8> ALifeMovement;       // what each model plays: 0 its idle, 1 walking, 2 running
	bool bInputDisabled = false;
};
