#pragma once

#include "CoreMinimal.h"
#include "Subsystems/GameInstanceSubsystem.h"
#include "NoolithAssetSubsystem.generated.h"

class UMaterialInterface;
class UMaterialInstanceDynamic;
class UStaticMesh;
class UTexture;
struct FNoolithMeshMaterial;
struct FNoolithPreparedMesh;

/**
 * Loads converted game data (written by NoolithConverter at install time) and caches the
 * Unreal objects built from it: textures, materials and meshes.
 *
 * Data location: <noolith.DataRoot>/<noolith.Game>/, e.g.
 *   <Project>/ConvertedData/cop_original/textures/wood/wood_board1.ntex
 *
 * Console:
 *   noolith.DataRoot <folder>              where converted data lives (default <Project>/ConvertedData)
 *   noolith.Game <name>                    soc|cs|cop + _original|_ee, or anomaly (default cop_original)
 *   noolith.ShowTexture <path> [alpha]     show a texture on screen, e.g. "wood/wood_board1"
 *   noolith.TestTextures [filter]          load every converted texture and report failures
 *   noolith.SpawnModel <path>              place a converted model in front of the player
 *   noolith.ListLevels                     list converted levels
 *   noolith.LoadLevel <name>               build a converted level and move the player into it
 *   noolith.ClearCache
 *   noolith.CreateBaseMaterials            (editor only) create the base materials, run once
 */
UCLASS()
class NOOLITH_API UNoolithAssetSubsystem : public UGameInstanceSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithAssetSubsystem* Get(const UObject* WorldContextObject);

	virtual void Deinitialize() override;

	/** Writes the textures used so far to <game data>/textures_used.txt (for noolith.ImportTextures). */
	void SaveUsedTextures();

	/**
	 * Where the player goes when the next level is built, instead of the level's own start (a saved
	 * game being loaded): the feet, the view, and the time of day and weather to set (TimeOfDay < 0
	 * and an empty Weather leave them).
	 */
	void SetNextStart(const FVector& Feet, const FRotator& View, float TimeOfDay, const FString& Weather);

	struct FNextStart
	{
		FVector Feet = FVector::ZeroVector;
		FRotator View = FRotator::ZeroRotator;
		float TimeOfDay = -1.0f;
		FString Weather;
	};
	/** Takes the start SetNextStart gave (once). */
	bool TakeNextStart(FNextStart& Out);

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

	/**
	 * Loads a converted mesh as a UStaticMesh with materials: "meshes/dynamics/weapons/wpn_lr300/wpn_lr300"
	 * or a path relative to the game data folder ending in .nmesh. Cached.
	 */
	UFUNCTION(BlueprintCallable, Category = "Noolith")
	UStaticMesh* LoadModel(const FString& GamePath);

	/**
	 * Loads a mesh file (path relative to the game data folder, with or without .nmesh). Prepared: the
	 * file already read and its mesh description filled on a worker thread (FNoolithMeshLoader::PrepareMesh).
	 */
	UStaticMesh* LoadMesh(const FString& RelativePath, FString& OutError, const FNoolithPreparedMesh* Prepared = nullptr);

	/** Material instance for an X-Ray shader + textures. Cached. Never null. */
	UMaterialInterface* GetMaterial(const FNoolithMeshMaterial& Material);

	/** "wood\\wood_board1.dds" -> "textures/wood/wood_board1" */
	static FString NormalizeTexturePath(const FString& GamePath);

	void ClearCache();

	/**
	 * What gets cached between BeginLevelLoads and EndLevelLoads (a level's own build steps: cell
	 * meshes, lightmaps, terrain textures, material instances, props) belongs to that level, and
	 * ReleaseLevel drops it from the caches again when the level goes. Loading the level again
	 * simply loads it again.
	 */
	void BeginLevelLoads(const FString& LevelName);
	void EndLevelLoads();
	void ReleaseLevel(const FString& LevelName);

	/** Re-applies noolith.Shininess / noolith.GroundShininess to every material made so far. */
	void RefreshShininess();
	int32 NumCachedTextures() const { return TextureCache.Num(); }

private:
	TOptional<FNextStart> NextStart;

	/** The caches hold one game's assets: switching game (noolith.Game, noolith.DataRoot) clears them. */
	void SyncCacheWithGame();
	FString CacheDir;

	/** Cache keys added while a level was loading, by level (see BeginLevelLoads). */
	struct FLevelKeys
	{
		TArray<FString> Textures;
		TArray<FString> Meshes;
		TArray<FString> Materials;
	};
	TMap<FString, FLevelKeys> LevelKeys;
	FString LoadingLevel;
	FLevelKeys* LoadingLevelKeys() { return LoadingLevel.IsEmpty() ? nullptr : &LevelKeys.FindOrAdd(LoadingLevel); }

	/** Bump texture key for a base texture key, from textures.json. */
	FString FindBumpTexture(const FString& TextureKey);
	void LoadTextureIndex();
	UMaterialInterface* GetBaseMaterial(uint32 Blend);

	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UTexture>> TextureCache;
	// Textures looked for and not found (their keys), so they are neither looked for nor reported again.
	TSet<FString> MissingTextures;

	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UStaticMesh>> MeshCache;

	UPROPERTY(Transient)
	TMap<FString, TObjectPtr<UMaterialInterface>> MaterialCache;

	UPROPERTY(Transient)
	TSet<TObjectPtr<UMaterialInstanceDynamic>> GroundMaterials;

	void ApplyShininess(UMaterialInstanceDynamic* Instance, bool bGround) const;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInterface>> BaseMaterials;

	TMap<FString, FString> BumpOfTexture;
	TMap<FString, float> DetailScaleOf;

	/** X-Ray terrain shaders (blender BmmD in shaders.xr): the four detail textures of the mask's R, G, B, A. */
	struct FTerrainShader
	{
		FString Detail[4];
	};
	TMap<FString, FTerrainShader> TerrainShaders;
	FString ShaderIndexDir;
	void LoadShaderIndex();
	UMaterialInterface* MakeTerrainMaterial(const FNoolithMeshMaterial& Material, const FTerrainShader& Shader, const FString& BaseKey);
	FString TextureIndexDir;
	bool bWarnedMissingBaseMaterials = false;

	/** 2D textures loaded this session, by game data folder. */
	TMap<FString, TSet<FString>> UsedTextures;
};
