#pragma once

#include "CoreMinimal.h"

#if WITH_EDITOR

/**
 * Editor only: a converted level's meshes imported as Nanite assets (NoolithNaniteImport.cpp).
 * noolith.LoadLevel keeps them up to date by itself: a level that isn't imported, or was imported
 * by an older importer, is imported (only what's missing or out of date) before it loads.
 */
namespace NoolithNaniteImport
{
	/** Every mesh of the level is imported, by an importer that is still current. */
	NOOLITH_API bool IsUpToDate(const FString& Game, const FString& Level);

	/**
	 * Imports the level's missing or out-of-date meshes (bAll: every mesh) in the background, with
	 * progress on screen; FNoolithProgress::IsAnyRunning() is true until it's done. Works while
	 * playing too. False if the level has no converted data.
	 */
	NOOLITH_API bool StartImport(const FString& Game, const FString& Level, bool bAll);
}

#endif // WITH_EDITOR
