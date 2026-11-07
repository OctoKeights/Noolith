#pragma once

#include "CoreMinimal.h"
#include "HAL/IConsoleManager.h"

/** One adjustable setting shown in the main menu's Settings page. */
struct FNoolithSetting
{
	FString Label;
	FString ConsoleVariable; // empty = Unreal's overall quality (scalability)
	float Min = 0.0f;
	float Max = 1.0f;
	bool bToggle = false;    // on/off instead of a slider
};

/**
 * Player settings: Noolith's console variables plus Unreal's overall graphics quality, saved in
 * GameUserSettings.ini ([Noolith]) and applied when the game starts.
 */
class NOOLITH_API FNoolithSettings
{
public:
	/**
	 * Priority Noolith sets its console variables with (the Settings page, the saved values,
	 * noolith.Test, noolith.LoadLevel): the console's own. Unreal ignores a write with a lower
	 * priority than the last one, so with one priority for all of them the latest write always wins.
	 */
	static constexpr EConsoleVariableFlags SetBy = ECVF_SetByConsole;

	static const TArray<FNoolithSetting>& All();

	/**
	 * Applies the saved values (once per run; later calls do nothing unless bForce). A variable
	 * already set from elsewhere (noolith.Test, the console, the command line, an ini file) keeps
	 * that value, as before.
	 */
	static void Load(bool bForce = false);
	static void Save();

	static float Get(const FNoolithSetting& Setting);
	static void Set(const FNoolithSetting& Setting, float Value);
};
