#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"

#include <memory>

#include "NoolithSurfaces.generated.h"

namespace noolith
{
class GameMaterialLibrary;
}

/** What's under a point: the level's collision triangle and its X-Ray game material. */
struct FNoolithSurfaceHit
{
	float GroundZ = 0.0f;       // cm
	int32 MaterialIndex = INDEX_NONE; // index into the game's gamemtl.xr
	FString MaterialName;       // "materials\\earth"
	bool bPassable = false;     // bushes and other things you walk through
	bool bLiquid = false;
};

/**
 * The X-Ray game materials (gamemtl.xr: surface types and the sounds made when they meet) and a
 * lookup of the material under any point of the current level.
 *
 * The converter writes each collision cell (levels/<name>/collision_<x>_<y>.nmesh) with one
 * section per game material ("gamemtl:<index>"). The cells are read again here on first use and
 * kept in a 2 m grid, so finding the surface under a foot or a blade of grass is a few triangle
 * tests and needs no physics. Used for footsteps and for placing grass.
 */
UCLASS()
class NOOLITH_API UNoolithSurfaceSubsystem : public UWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithSurfaceSubsystem* Get(const UWorld* World);

	virtual bool ShouldCreateSubsystem(UObject* Outer) const override { return true; }
	virtual void Deinitialize() override;

	/** Starts answering queries for a level (its folder in the converted data). */
	void SetLevel(const FString& LevelDir);
	void ClearLevel();

	/**
	 * The highest level surface at (Point.X, Point.Y) between Point.Z + Up and Point.Z - Down (cm).
	 * bSkipPassable ignores bushes and the like. Returns false if there's none.
	 */
	bool FindSurface(const FVector& Point, float Up, float Down, FNoolithSurfaceHit& Out, bool bSkipPassable = false);

	/** The game's materials (loaded with the first level); nullptr if gamemtl.xr is missing. */
	const noolith::GameMaterialLibrary* GetMaterials();

	/** True if the level's collision has per-triangle materials (converter 0.4 and later). */
	bool HasMaterials() const { return bHasMaterials; }

private:
	struct FCell
	{
		TArray<FVector3f> Positions;
		TArray<uint32> Indices;      // 3 per triangle
		TArray<int16> Materials;     // 1 per triangle
		TArray<TArray<int32>> Grid;  // triangles per 2 m bucket
		FVector2f Min = FVector2f::ZeroVector;
		int32 SizeX = 0, SizeY = 0;
		bool bLoaded = false;
	};
	FCell* GetCell(int32 X, int32 Y);
	bool QueryCell(FCell& Cell, const FVector& Point, float Top, float Bottom, bool bSkipPassable, FNoolithSurfaceHit& Out);

	FString LevelDir;
	TMap<FIntPoint, TUniquePtr<FCell>> Cells;
	bool bHasMaterials = false;
	int32 DefaultMaterial = INDEX_NONE;

	FString MaterialsFile;
	std::shared_ptr<noolith::GameMaterialLibrary> Materials;
};
