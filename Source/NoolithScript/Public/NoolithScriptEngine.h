#pragma once

#include "CoreMinimal.h"

NOOLITHSCRIPT_API DECLARE_LOG_CATEGORY_EXTERN(LogNoolithScript, Log, All);

// The game core in Rust, through its C interface (Rust/noolith-ffi/include/noolith.h).
#include "noolith.h"

/** What the shooter is doing this frame (the actor's accuracy). */
struct FNoolithShooterState
{
	float Velocity = 0.0f;        // cm/s
	float AngularVelocity = 0.0f; // degrees/s of the view
	bool bCrouch = false;
	bool bAccelerated = true;     // running (X-Ray's normal pace)
};

/** A sound of the weapon in hand: a game sound path ("weapons\\ak74_shot"), its volume and delay. */
struct FNoolithWeaponSound
{
	FString Sound;
	float Volume = 1.0f;
	float Delay = 0.0f;
};

/** What the weapon in the player's hands did this frame (FNoolithScriptEngine::UpdateWeapon). */
struct FNoolithWeaponFrame
{
	/** Bullets that left the barrel (X-Ray space; the bullets subsystem flies them). */
	TArray<NoolithShot> Shots;
	TArray<FNoolithWeaponSound> Sounds;
	/** A shot this frame: the muzzle's flame, smoke, shells and light. */
	bool bShot = false;
	FString FlameParticles, SmokeParticles, ShellParticles;
	bool bLight = false;
	FLinearColor LightColor = FLinearColor::Black;
	float LightRange = 0.0f; // metres
	float LightTime = 0.0f;  // seconds
	/** The camera's recoil this frame (degrees to add; pitch up is positive). */
	float RecoilPitch = 0.0f;
	float RecoilYaw = 0.0f;
	bool bZoomed = false;
	bool bScopeShown = false; // the scope's picture covers the screen: don't draw the hands
	float ZoomFov = 0.0f; // the scope's field of view when zoomed (0: none)
};

/**
 * What the post-process effectors playing do to the picture this frame (X-Ray's SPPInfo): the
 * picture's colour x Base x 2, its grey version (weighed by GrayColor) mixed in by Gray, Add
 * added; blur, the double image's offsets and the noise.
 */
struct FNoolithPostProcess
{
	bool bActive = false; // false: nothing playing, the picture as it is
	FLinearColor Base = FLinearColor(0.5f, 0.5f, 0.5f);
	FLinearColor GrayColor = FLinearColor(0.333f, 0.333f, 0.333f);
	FLinearColor Add = FLinearColor::Black;
	float Gray = 0.0f;
	float Blur = 0.0f;
	float DualityH = 0.0f;
	float DualityV = 0.0f;
	float NoiseIntensity = 0.0f;
	float NoiseGrain = 1.0f;
	float NoiseFps = 10.0f;
};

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

/** An item lying in the levels (the game's world), X-Ray space. */
struct FNoolithWorldItem
{
	uint32 Id = 0;
	FString Section;
	float Position[3] = {0.0f, 0.0f, 0.0f};
};

/** The player's view, for device() (Unreal space). */
struct FNoolithScriptView
{
	FVector Position = FVector::ZeroVector;
	FRotator Rotation = FRotator::ZeroRotator;
	/** Horizontal, in degrees, as Unreal's cameras have it (device().fov is X-Ray's vertical one). */
	float Fov = 90.0f;
	FIntPoint ViewportSize = FIntPoint(1920, 1080);
};

/** A world sound the scripts play (sound_object), in Unreal terms. */
struct FNoolithScriptSound
{
	FString Name;          // "anomaly\\teleport_incoming" (a game sound path, no extension)
	TArray<FString> Tails; // played one after another once it ends (attach_tail)
	bool bPositioned = false; // at Position, else 2D
	FVector Position = FVector::ZeroVector; // Unreal space
	bool bLooped = false;
	float Delay = 0.0f;    // seconds
	float Volume = 1.0f;   // times the file's own
	float Frequency = 1.0f;
	float MinDistance = 0.0f; // metres; 0: the file's own
	float MaxDistance = 0.0f;
};

/**
 * The scripts' world sounds and particle effects (sound_object, particles_object), which the game
 * plays: FNoolithScriptEngine::Effects. Handles are the game's own, 0 for none.
 */
class INoolithScriptEffects
{
public:
	virtual ~INoolithScriptEffects() = default;
	virtual uint32 StartSound(const FNoolithScriptSound& Sound) = 0;
	/** A playing sound's new position, volume, frequency and distances. */
	virtual void UpdateSound(uint32 Handle, const FNoolithScriptSound& Sound) = 0;
	virtual void StopSound(uint32 Handle, bool bDeferred) = 0;
	/** Playing, or waiting for its delay. */
	virtual bool IsSoundPlaying(uint32 Handle) = 0;
	virtual uint32 GetSoundLengthMs(const FString& Name) = 0;
	virtual uint32 StartParticles(const FString& Name, const FVector& Position) = 0;
	virtual void MoveParticles(uint32 Handle, const FVector& Position) = 0;
	/** Deferred: the particles already out live on. */
	virtual void StopParticles(uint32 Handle, bool bDeferred) = 0;
	/** Gone at once (the script object went). */
	virtual void RemoveParticles(uint32 Handle) = 0;
	virtual bool AreParticlesPlaying(uint32 Handle) = 0;
	virtual bool AreParticlesLooped(const FString& Name) = 0;
};

/**
 * A person or monster of the A-Life simulation coming onto the level around the player (switched
 * online) or leaving it (offline, or released): FNoolithScriptEngine::TakeALifeSwitches.
 */
struct FNoolithALifeSwitch
{
	uint16 Id = 0xFFFF;
	bool bOnline = false;
	FString Name;    // its object name ("zat_b7_stalker_victim_16584")
	FString Section; // its spawn section ("sim_default_stalker_1"): its condition and immunities
	FString Visual;  // its model ("actors\\stalker_neutral\\stalker_neutral_2_mask"), its specific character's
	FVector Position = FVector::ZeroVector; // Unreal space, cm (its feet, on the AI's graph)
	float Yaw = 0.0f;                       // degrees, Unreal
	bool bAlive = true;
	bool bStalker = false;   // a person (a stalker or trader), else a monster
	uint16 Squad = 0xFFFF;   // its squad (0xFFFF: none)
	int32 SquadIndex = 0;    // its place in the squad (0: the commander)
};

/** Where an online person or monster is this frame, walking the level (FNoolithScriptEngine::GetCreaturePoses). */
struct FNoolithCreaturePose
{
	uint16 Id = 0xFFFF;
	FVector Position = FVector::ZeroVector; // Unreal space, cm (its feet)
	float Yaw = 0.0f;                       // degrees, Unreal
	uint8 Movement = 0;                     // 0 standing, 1 walking, 2 running
};

/**
 * The game's scripts running as in X-Ray, in the game core (Rust/noolith-script, through
 * noolith.h's noolith_engine_*), with the player's game around them (noolith_game_*). Every call
 * into the engine and the player's game goes through here, in this module: the core keeps some
 * of its state per copy of the library, and each module DLL has its own copy.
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

	/** The engine was made (its Lua state opened). */
	bool IsValid() const { return Engine != nullptr; }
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

	// --- The A-Life simulation --------------------------------------------------------------------

	/** The game runs the simulation of its all.spawn: the people and monsters come from it. */
	bool HasALife() const;

	/**
	 * The scripts' sampling profiler (LuaJIT's: the call stack every IntervalMs): where the scripts'
	 * time goes until StopProfile, which returns the samples, a summary for the log (the busiest
	 * functions and lines) and the stacks in the folded format flame graph tools read.
	 */
	void StartProfile(int32 IntervalMs = 1);
	bool IsProfiling() const;
	/** Before the scripts' frame: drops the profiler's ticks from between frames (Engine::DropProfileGap). */
	void DropProfileGap();
	int32 StopProfile(FString& OutSummary, FString& OutFolded);
	/**
	 * A frame of the simulation, after the actor's UpdateObject (it switches around the actor): who
	 * comes onto the level and who goes (TakeALifeSwitches), the scheduler's updates.
	 */
	void UpdateALife();
	/** The people and monsters that came onto the level or left it since the last call, in order. */
	TArray<FNoolithALifeSwitch> TakeALifeSwitches();
	/** One of them died on the level (KillerId: who killed it, 0 the player, 0xFFFF none): its squad and smart terrain hear of it. */
	void ALifeObjectDied(uint16 Id, uint16 KillerId);
	/** "6968 objects: 123 squads, 1090 people and monsters (14 online), 215 smart terrains; the actor on zaton" */
	FString DescribeALife() const;
	/** The online people and monsters where they've walked to this frame (on the level graph, to their smart terrains' jobs). */
	TArray<FNoolithCreaturePose> GetCreaturePoses() const;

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

	// --- The game's UI (drawn by the Noolith module) --------------------------------------------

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
	/** What the UI's last frame draws, back to front (it lives until the next call); none before the UI is made. */
	TConstArrayView<NoolithDrawQuad> GetUiDrawList() const;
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

	// --- The player and the game's own HUD, inventory and PDA -------------------------------------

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
	/** The first-person hands and the item in them (X-Ray's player_hud), kept with the actor; the front end shows them. Text lives until the next call. */
	bool GetHands(NoolithHands& Out) const;
	/** The hands' motion started: how long it runs (seconds; 0: the model has none). Only then does it run down. */
	void SetHandsMotionLength(float Seconds);
	/** Whether the scripts let the hands and their item be drawn: level.show_weapon, and no hide_weapon in force (a no-weapon zone, a cutscene). */
	bool IsWeaponShown() const;
	/**
	 * A frame of the weapon in the player's hands, after UpdateActor: the trigger (the game's keys), the
	 * shots fired along Direction from Eye (Unreal space), the hands following (drawing, shooting,
	 * reloading), the sounds, the recoil. Updates the hands' clock too.
	 */
	/**
	 * A frame of the post-process effectors (the scripts' level.add_pp_effector, night vision):
	 * what to do to the picture now.
	 */
	FNoolithPostProcess UpdatePostEffectors(float DeltaSeconds);
	FNoolithWeaponFrame UpdateWeapon(float DeltaSeconds, const FVector& Eye, const FVector& Direction, const FNoolithShooterState& State);
	/** A hit on the player (a bullet, an anomaly, a fall): the belt's artefacts, the outfit, the immunities. */
	FNoolithActorStatus HitActor(const NoolithHit& Hit);
	/** The chance a bullet at the player really hits (hit_probability for the difficulty). */
	float GetActorHitProbability() const;
	/** The world's ballistics ([bullet_manager]; Shadow of Chernobyl's shooting rules for its data). */
	const NoolithBallistics& GetBallistics() const;
	/** The game's system.ltx with the item configs (nullptr before it's read); owned here. */
	const NoolithIni* GetSystemIni() const;
	/** g_game_difficulty (0 novice .. 3 master): the actor's immunities and the hit power of its weapons. */
	void SetDifficulty(int32 Difficulty);

	/** The HUD over the level (with the inventory and PDA its keys open): on while a level is played. */
	void SetGameUiActive(bool bActive);
	bool IsGameUiActive() const;
	/** A key in the game (DIK code): the inventory, PDA, quick slots, weapon slots. True if the UI took it. */
	bool GameUiKey(int32 Dik, bool bDown);
	/** The inventory or PDA is open (the game's own input stops, the cursor shows). */
	bool IsGameDialogOpen() const;
	/** Closes the game's dialogs (the main menu opening over them). */
	void CloseGameDialogs();
	/** Lets go of the weapon's trigger and zoom (the menu or a pause takes the keys). */
	void ReleaseWeapon();
	/** Items the player threw out (ids in the game's world), for the front end to place; emptied by the call. */
	TArray<uint32> TakeDroppedItems();

	// --- Items lying in the world -------------------------------------------------------------------

	/** The items lying in the world's level now. */
	TArray<FNoolithWorldItem> GetWorldItems() const;
	bool FindWorldItem(uint32 Id, FNoolithWorldItem& Out) const;
	/** One of the level's own items (SpawnKey "zaton:1234"): its id, or 0 if the player took it before. */
	uint32 AddSpawnedWorldItem(const FString& Section, const FString& SpawnKey, const float Position[3]);
	/** A new item put into the level: its id. */
	uint32 AddNewWorldItem(const FString& Section, const float Position[3]);
	void TakeWorldItem(uint32 Id);
	/** Where an item lies now (it fell, rolled, was pushed). */
	void MoveWorldItem(uint32 Id, const float Position[3]);
	/** The level being played: its dropped items come back, its taken ones stay taken. */
	void SetWorldLevel(const FString& Level);
	/**
	 * Which item the player can pick up (Unreal space: the feet, the eye, the view): within 2 m,
	 * near the view's line, one the front end can see. Shows its icon on the HUD. Returns its id, 0 if none.
	 */
	uint32 UpdatePickup(const FVector& Feet, const FVector& Eye, const FVector& Direction, TFunctionRef<bool(uint32 Id)> Visible);
	/** The use key was pressed since the last call. */
	bool TakeUseRequest();
	/** The use key is waiting to be taken (TakeUseRequest takes it). */
	bool PeekUseRequest() const;
	/**
	 * The player tries to talk to a person of the simulation on the level, as the use key on them
	 * does (CActor::TryToTalk): false if they won't (their scripts don't allow it, one of the two
	 * is dead). The game's talk window opens over the talk and closes with it.
	 */
	bool TryTalk(uint16 Id);
	/**
	 * The player searches a body of the simulation on the level, as the use key on it does: false
	 * if it isn't dead or is closed to searching. The game's search window opens (the actor menu
	 * with the body's things on the left) and the search ends when it closes.
	 */
	bool TrySearch(uint16 Id);
	/**
	 * The tip under the crosshair for what the use key would do: the person, body or box of the
	 * simulation the player looks at (0xFFFF for none), else the item that can be picked up.
	 * "Speak (F)", "Search body (F)", a box's or a script's own text.
	 */
	void ShowUseTip(uint16 LookedAt);
	/** A talk is on (its window has the keys). */
	bool IsTalking() const;
	/** Picks an item up into the inventory: false if it can't be carried (it stays where it is). */
	bool PickUp(uint32 Id);
	/** The world's items for a saved game, and back. */
	FString GetWorldJson() const;
	bool SetWorldJson(const FString& Json);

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
	 * A level object comes in, named by its id: bound to its section's script_binding
	 * (CScriptBinder), its binder's reload, reinit and net_spawn run. Position and direction in
	 * Unreal space (cm). False if the id is taken, or if the script refused to spawn it (it's
	 * destroyed then, as in X-Ray).
	 */
	bool SpawnObject(uint16 Id, const FString& Name, const FString& Section, const FVector& Position, const FVector& Direction);
	/** A frame of the object: its binder's update, by the time of the last Advance. */
	void UpdateObject(uint16 Id, const FVector& Position, const FVector& Direction);
	/** The object goes (its binder's net_destroy first). */
	void DestroyObject(uint16 Id);
	/** The object's script is running (it has one, and no error stopped it). */
	bool IsObjectRunning(uint16 Id) const;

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
	/** sound_object and particles_object: what plays them (the game sets it with the level). */
	TSharedPtr<INoolithScriptEffects> Effects;

	/** Unreal space (cm) <-> X-Ray space (metres: x right, y up, z forward). */
	static void ToXray(const FVector& V, float Out[3], float Scale = 0.01f);
	static FVector FromXray(const float In[3], float Scale = 100.0f);

private:
	friend struct FNoolithScriptHostCalls;
	/** The player's game for this engine's data, kept across engines (levels, script restarts). */
	NoolithGame* Game() const;

	FString DataDir;
	NoolithEngine* Engine = nullptr;
	bool bGameStarted = false;
	/** The frame's delta in whole milliseconds (X-Ray's Device.dwTimeDelta), for the objects and the simulation. */
	uint32 DeltaMs = 0;
	mutable NoolithBallistics Ballistics = {};
	mutable NoolithIni* SystemIni = nullptr;
};
