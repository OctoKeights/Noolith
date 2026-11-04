#pragma once

#include "CoreMinimal.h"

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
	static const TArray<FNoolithSetting>& All();

	/** Applies the saved values (once per run; later calls do nothing unless bForce). */
	static void Load(bool bForce = false);
	static void Save();

	static float Get(const FNoolithSetting& Setting);
	static void Set(const FNoolithSetting& Setting, float Value);
};
