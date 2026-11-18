#include "NoolithSettings.h"
#include "NoolithLog.h"

#include "Engine/Engine.h"
#include "GameFramework/GameUserSettings.h"
#include "HAL/IConsoleManager.h"
#include "Misc/ConfigCacheIni.h"

namespace
{
	const TCHAR* SettingsSection = TEXT("Noolith");
	bool bSettingsLoaded = false;
}

const TArray<FNoolithSetting>& FNoolithSettings::All()
{
	static const TArray<FNoolithSetting> Settings = {
		{TEXT("Graphics quality"), TEXT(""), 0.0f, 4.0f},
		{TEXT("Field of view"), TEXT("noolith.FOV"), 60.0f, 110.0f},
		{TEXT("Mouse sensitivity"), TEXT("noolith.MouseSensitivity"), 0.1f, 3.0f},
		{TEXT("Sound volume"), TEXT("noolith.SoundVolume"), 0.0f, 1.0f},
		{TEXT("Ambient volume"), TEXT("noolith.AmbientVolume"), 0.0f, 1.0f},
		{TEXT("Footstep volume"), TEXT("noolith.FootstepVolume"), 0.0f, 2.0f},
		{TEXT("Reverb"), TEXT("noolith.Reverb"), 0.0f, 2.0f},
		{TEXT("Grass distance (m)"), TEXT("noolith.GrassDistance"), 20.0f, 200.0f},
		{TEXT("Grass spacing (m)"), TEXT("noolith.GrassDensity"), 0.2f, 0.6f},
		{TEXT("Fog"), TEXT("noolith.FogScale"), 0.0f, 1.0f},
		{TEXT("Shininess"), TEXT("noolith.Shininess"), 0.0f, 1.0f},
		{TEXT("Lamp brightness"), TEXT("noolith.LampIntensity"), 0.0f, 20.0f},
		{TEXT("Terrain detail repeat"), TEXT("noolith.TerrainDetailScale"), 0.25f, 4.0f},
		{TEXT("Game time speed"), TEXT("noolith.TimeFactor"), -1.0f, 600.0f},
		{TEXT("Original skies"), TEXT("noolith.GameSky"), 0.0f, 1.0f, true},
		{TEXT("Level lamps"), TEXT("noolith.LevelLights"), 0.0f, 1.0f, true},
		{TEXT("Lamp shadows"), TEXT("noolith.LampShadows"), 0.0f, 1.0f, true},
		{TEXT("Nanite levels"), TEXT("noolith.LevelNanite"), 0.0f, 1.0f, true},
		{TEXT("Grass"), TEXT("noolith.Grass"), 0.0f, 1.0f, true},
		{TEXT("Particle effects"), TEXT("noolith.Particles"), 0.0f, 1.0f, true},
		{TEXT("Clouds"), TEXT("noolith.Clouds"), 0.0f, 1.0f, true},
		{TEXT("Changing weather"), TEXT("noolith.DynamicWeather"), 0.0f, 1.0f, true},
		{TEXT("Level props"), TEXT("noolith.LevelProps"), 0.0f, 1.0f, true},
	};
	return Settings;
}

float FNoolithSettings::Get(const FNoolithSetting& Setting)
{
	if (Setting.ConsoleVariable.IsEmpty())
	{
		return GEngine && GEngine->GetGameUserSettings() ? static_cast<float>(GEngine->GetGameUserSettings()->GetOverallScalabilityLevel()) : 3.0f;
	}
	IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(*Setting.ConsoleVariable);
	return Var ? Var->GetFloat() : 0.0f;
}

void FNoolithSettings::Set(const FNoolithSetting& Setting, float Value)
{
	Value = FMath::Clamp(Value, Setting.Min, Setting.Max);
	if (Setting.bToggle)
	{
		Value = Value >= 0.5f ? 1.0f : 0.0f;
	}
	if (Setting.ConsoleVariable.IsEmpty())
	{
		if (UGameUserSettings* User = GEngine ? GEngine->GetGameUserSettings() : nullptr)
		{
			User->SetOverallScalabilityLevel(FMath::RoundToInt(Value));
			User->ApplySettings(false);
		}
		return;
	}
	if (IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(*Setting.ConsoleVariable))
	{
		// Integer console variables take whole numbers.
		Var->Set(*FString::SanitizeFloat(Value), SetBy);
	}
}

void FNoolithSettings::Load(bool bForce)
{
	if ((bSettingsLoaded && !bForce) || !GConfig)
	{
		return;
	}
	bSettingsLoaded = true;
	for (const FNoolithSetting& Setting : All())
	{
		if (Setting.ConsoleVariable.IsEmpty())
		{
			continue; // Unreal loads its own quality settings
		}
		// Set from somewhere with a say over the player's settings already (the command line, the
		// console, noolith.Test, an ini file): that value stays.
		IConsoleVariable* Var = IConsoleManager::Get().FindConsoleVariable(*Setting.ConsoleVariable);
		if (!Var || (static_cast<uint32>(Var->GetFlags()) & static_cast<uint32>(ECVF_SetByMask)) > static_cast<uint32>(ECVF_SetByGameSetting))
		{
			continue;
		}
		FString Value;
		if (GConfig->GetString(SettingsSection, *Setting.ConsoleVariable, Value, GGameUserSettingsIni) && !Value.IsEmpty())
		{
			Set(Setting, FCString::Atof(*Value));
		}
	}
}

void FNoolithSettings::Save()
{
	if (!GConfig)
	{
		return;
	}
	for (const FNoolithSetting& Setting : All())
	{
		if (!Setting.ConsoleVariable.IsEmpty())
		{
			GConfig->SetString(SettingsSection, *Setting.ConsoleVariable, *FString::SanitizeFloat(Get(Setting)), GGameUserSettingsIni);
		}
	}
	GConfig->Flush(false, GGameUserSettingsIni);
	if (UGameUserSettings* User = GEngine ? GEngine->GetGameUserSettings() : nullptr)
	{
		User->SaveSettings();
	}
}
