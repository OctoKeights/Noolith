#pragma once

#include "CoreMinimal.h"

/** True while noolith.Convert is running (it converts on a background thread). */
NOOLITH_API bool NoolithIsConverting();

/** Names of the installed games noolith.Convert accepts ("soc_original", "cop_ee", ...). */
NOOLITH_API TArray<FString> NoolithDetectGameNames();

/**
 * State of a game's converted data folder: missing, made by an older converter (it lacks data newer
 * features need, e.g. collision materials for footsteps; convert again), or current.
 */
enum class ENoolithDataState : uint8
{
	Missing,
	Outdated,
	Current,
};
NOOLITH_API ENoolithDataState NoolithGetDataState(const FString& GameDataDir);

/** The converter version that made a game's data ("0.3.0"; empty if not converted). */
NOOLITH_API FString NoolithGetDataVersion(const FString& GameDataDir);

/** The converter version this build writes ("0.4.0"). */
NOOLITH_API FString NoolithConverterVersion();

/**
 * Where converted data goes when noolith.DataRoot isn't set: <Project>/ConvertedData in the editor; in
 * a packaged game the same folder next to the game if it exists, else the user's local app data
 * (Windows: %LOCALAPPDATA%/Noolith/ConvertedData), since the game's own folder may be read-only.
 */
NOOLITH_API FString NoolithDefaultDataRoot();
