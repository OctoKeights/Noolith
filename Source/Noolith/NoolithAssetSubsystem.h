#pragma once

#include "CoreMinimal.h"
#include "Subsystems/GameInstanceSubsystem.h"
#include "NoolithAssetSubsystem.generated.h"

class UTexture;

/**
 * Loads converted game data (written by NoolithConverter at install time) and caches the
 * Unreal objects built from it.
 *
 * Data location: <noolith.DataRoot>/<noolith.Game>/, e.g.
 *   <Project>/ConvertedData/cop_original/textures/wood/wood_board1.ntex
 *
 * Console:
 *   noolith.DataRoot <folder>       where converted data lives (default <Project>/ConvertedData)
 *   noolith.Game <name>             soc|cs|cop + _original|_ee (default cop_original)
 *   noolith.ShowTexture <path> [alpha]   show a texture on screen, e.g. "wood/wood_board1"
 *   noolith.TestTextures [filter]   load every converted texture and report failures
 *   noolith.ClearCache
 */
UCLASS()
class NOOLITH_API UNoolithAssetSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithAssetSubsystem* Get(const UObject* WorldContextObject);

	/** Folder holding the converted data for the selected game. */
	UFUNCTION(BlueprintPure, Category = "Noolith")
	FString GetGameDataDir() const;

	/**
	 * Loads a texture by game path: "textures/wood/wood_board1", "wood\\wood_board1",
	 * "levels/zaton/lmap#1_1" (extension optional). Cached; returns nullptr if it can't be loaded.
	 */
	UFUNCTION(BlueprintCallable, Category = "Noolith")
	UTexture* LoadTexture(const FString& GamePath);

	/** Same as LoadTexture, with the reason on failure. */
	UTexture* TryLoadTexture(const FString& GamePath, FString& OutError);

	/** "wood\\wood_board1.dds" -> "textures/wood/wood_board1" */
	static FString NormalizeTexturePath(const FString& GamePath);

	void ClearCache();
	int32 NumCachedTextures() const { return TextureCache.Num(); }

private:
	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UTexture>> TextureCache;
};
