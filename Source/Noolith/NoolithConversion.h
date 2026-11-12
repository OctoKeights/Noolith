#pragma once

#include "CoreMinimal.h"

/** True while noolith.Convert is running (it converts on a background thread). */
NOOLITH_API bool NoolithIsConverting();

/**
 * Names of the installed games noolith.Convert accepts ("soc_original", "cop_ee", "anomaly", ...):
 * those found through GOG, Steam and Epic, and those in folders the player added.
 */
NOOLITH_API TArray<FString> NoolithDetectGameNames();

/**
 * Game folders the player added (noolith.AddGame, or the main menu's Install page) for installs the
 * stores don't know about, such as S.T.A.L.K.E.R. Anomaly. Kept in the user's settings.
 */
NOOLITH_API TArray<FString> NoolithGameFolders();
/** Adds a folder if it holds a game Noolith recognises; OutName is its name, OutError why not. */
NOOLITH_API bool NoolithAddGameFolder(const FString& Folder, FString& OutName, FString& OutError);
NOOLITH_API void NoolithRemoveGameFolder(const FString& Folder);

/**
 * State of a game's converted data folder (its manifest.json): missing, outdated (a step is missing,
 * was interrupted or limited to some files, or was made by a converter whose output of that step has
 * changed since; convert again), or current.
 *
 * bCheckSource also compares the install the data was converted from with the fingerprint each step
 * recorded (its archives' and gamedata's loose files' sizes and dates): a patch or a mod installed
 * since makes the data outdated. That lists the install's files (a few milliseconds), so it's for
 * loading a level, not for every frame. bOutSourceChanged (if given) says whether it did.
 */
enum class ENoolithDataState : uint8
{
	Missing,
	Outdated,
	Current,
};
NOOLITH_API ENoolithDataState NoolithGetDataState(const FString& GameDataDir, bool bCheckSource = false, bool* bOutSourceChanged = nullptr);

/** The converter version that made a game's data ("0.4.1"; empty if not converted or not current). */
NOOLITH_API FString NoolithGetDataVersion(const FString& GameDataDir);

/**
 * The steps a game's data needs converted again, for noolith.Convert's steps= ("models,levels"; empty
 * if current). bCheckSource as for NoolithGetDataState.
 */
NOOLITH_API FString NoolithGetOutdatedSteps(const FString& GameDataDir, bool bCheckSource = false);

/** The converter version this build writes ("0.4.1"). */
NOOLITH_API FString NoolithConverterVersion();

/**
 * Where converted data goes when noolith.DataRoot isn't set: <Project>/ConvertedData in the editor; in
 * a packaged game the same folder next to the game if it exists, else the user's local app data
 * (Windows: %LOCALAPPDATA%/Noolith/ConvertedData), since the game's own folder may be read-only.
 */
NOOLITH_API FString NoolithDefaultDataRoot();
