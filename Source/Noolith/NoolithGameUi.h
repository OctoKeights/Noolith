#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"
#include "NoolithGameUi.generated.h"

class FNoolithScriptEngine;
class SNoolithGameUi;
class UAudioComponent;

/**
 * The games' own user interface, drawn by Unreal: the UI core (Converter/NoolithData/Ui, X-Ray's
 * window classes laid out in the games' 1024x768 space from their ui\*.xml) produces a list of
 * textured quads each frame, which one Slate widget draws over the view with the games' UI
 * textures and fonts; the widget's mouse and keys go back to the core.
 *
 * It hosts the game's main menu (CMainMenu, the scripts' main_menu class): OpenMainMenu shows it,
 * as "main_menu on" does; the menu's own console commands come back here ("start server(... new)"
 * starts a new game on the game's first level, "quit" returns to Noolith's launcher, "save" and
 * "load" the saved games). In a level, Escape opens it over the paused game, as X-Ray does.
 * noolith.MainMenu [on|off] from the console.
 *
 * In a level it draws the game's HUD (health, stamina, ammo, the warning icons, the quick slots)
 * and opens the inventory and the PDA with the player's keys (I, P, F1..F4, 1..6, R by default);
 * with one open the mouse works the UI and the player stops. The player's inventory and condition
 * (NoolithData/Game, kept by the script engine's side across levels) are worked out every frame
 * from what the character does, and the character is held back when exhausted or overweight.
 */
UCLASS()
class NOOLITH_API UNoolithGameUiSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithGameUiSubsystem* Get(const UWorld* World);

	/** Shows the game's main menu (the current noolith.Game's). False if its scripts can't make it. */
	bool OpenMainMenu();
	void CloseMainMenu();
	bool IsMenuActive() const;
	/** Logs this frame's quads by texture (noolith.UiQuads). */
	void LogQuads() const;
	/** Presses a key by X-Ray's name (I, P, 1, F1, ESCAPE): a game key when no dialog is open, else a key in the dialog or menu (noolith.Key). */
	void PressKey(const FString& Name);

	/** The level a new game of the current game starts on ("zaton", "l01_escape", "marsh"). */
	static FString NewGameLevel(const FString& Game);

	virtual void Tick(float DeltaTime) override;
	virtual bool IsTickableWhenPaused() const override { return true; }
	virtual TStatId GetStatId() const override;
	virtual bool DoesSupportWorldType(const EWorldType::Type WorldType) const override;
	virtual void Deinitialize() override;

	// From the widget (positions in UI units).
	void MouseMove(float X, float Y);
	void MouseButton(int32 Button, bool bDown);
	void MouseWheel(float Delta);
	void Key(int32 Dik, bool bDown);
	void TextInput(const FString& Text);

private:
	float DeadFor = 0.0f;        // seconds the player has been dead
	bool bDeathMenuShown = false;

	/** The script engine of this world's game, with the UI's hooks set. Null when there's none. */
	FNoolithScriptEngine* Scripts(bool bAcquire);
	void SetHooks(FNoolithScriptEngine* Engine);
	bool OnConsole(const FString& Command);
	void RunPending();
	/** The saved game's file for a name ("<saves>/<name>.scop"); empty when there's no game. */
	FString SaveFile(const FString& Name) const;
	/** "save <name>": the level, the player's place and view, the clock and weather. */
	void SaveGame(const FString& Name);
	/** "load <name>": the saved game's level, with the player where it was saved. */
	void LoadGame(const FString& Name);
	/** The widget on the viewport; bInput: it takes the mouse and keys (a menu or dialog), else it's only drawn. */
	void ShowWidget(bool bInput = true);
	void HideWidget();
	/** A frame in a level: the actor, the game's keys, the HUD and the dialogs. */
	void TickGame(FNoolithScriptEngine* Engine, float DeltaTime);
	void UpdateActor(FNoolithScriptEngine* Engine, float DeltaTime);
	void PollGameKeys(FNoolithScriptEngine* Engine);
	bool LevelLoaded() const;
	void UpdateMusic(FNoolithScriptEngine* Engine);
	void StopMusic();

	TSharedPtr<SNoolithGameUi> Widget;
	FNoolithScriptEngine* HookedEngine = nullptr;
	TSet<int32> HeldKeys;
	TArray<FString> Pending; // console commands from the menu's scripts, run on the next tick
	/** The menu's music: the track playing (two for a left/right pair), and which played last. */
	TArray<TWeakObjectPtr<UAudioComponent>> Music;
	int32 LastTrack = -1;
	bool bPausedByMenu = false;
	bool bWasActive = false;
	bool bWidgetInput = false; // the widget has the input (a menu or dialog) rather than the player
};
