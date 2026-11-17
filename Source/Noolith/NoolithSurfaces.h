#pragma once

#include "CoreMinimal.h"
#include "Subsystems/WorldSubsystem.h"

#include "noolith.h"

#include <memory>

#include "NoolithSurfaces.generated.h"

struct FNoolithMeshData;

/** A handle on the game's materials that frees itself. */
using FNoolithMaterialsPtr = std::unique_ptr<NoolithMaterials, decltype(&noolith_materials_free)>;

/** A game material of gamemtl.xr (X-Ray's SGameMtl), read out of the handle once. */
struct FNoolithGameMaterial
{
	FString Name;              // "materials\\earth"
	NoolithMaterial Info = {}; // flags (NOOLITH_MATERIAL_*), friction, flotation...; Info.name isn't kept: use Name
};

/**
 * Removes the triangles of walk-through game materials (bushes, grass: "passable" in gamemtl.xr)
 * from a collision cell, as X-Ray lets the player and NPCs walk through them. Sections name their
 * material "gamemtl:<id>". Returns the number of triangles removed.
 */
NOOLITH_API int32 NoolithRemovePassableTriangles(FNoolithMeshData& Collision, const NoolithMaterials* Materials);

/** Loads <game data>/gamemtl.xr; empty if it's missing or doesn't read. */
NOOLITH_API FNoolithMaterialsPtr NoolithLoadGameMaterials(const FString& GameDataDir);

/** Which surfaces FindSurface looks through. */
enum class ENoolithSurfaceSkip : uint8
{
	None,
	Passable,      // bushes, water...: what you walk through (grass placement)
	ActorObstacle, // invisible walls only, as the actor's material pick (footsteps: water and bushes count)
};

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
 * section per game material ("gamemtl:<id>"). The cells are read again here on first use and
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
	 * Skip: surfaces to look through. Returns false if there's none.
	 */
	bool FindSurface(const FVector& Point, float Up, float Down, FNoolithSurfaceHit& Out, ENoolithSurfaceSkip Skip = ENoolithSurfaceSkip::None);

	/**
	 * Every level triangle over the rectangle [MinX, MaxX] x [MinY, MaxY] that reaches into
	 * [Bottom, Top] (cm), but passable ones (bushes) only if !bSkipPassable, appended to Out as 3
	 * corners in X-Ray metres (x = Unreal Y, y = Unreal Z, z = Unreal X) in the level's winding; w of
	 * the first corner is 1 for liquids. Used to place grass and for the particles that collide.
	 * Returns the number of triangles added.
	 */
	int32 GatherTriangles(float MinX, float MinY, float MaxX, float MaxY, float Bottom, float Top, TArray<FVector4f>& Out,
		bool bSkipPassable = true);

	/**
	 * The level triangle a trace hit at Point (any slope: walls and ceilings too, within Tolerance cm of
	 * its plane), and its game material. Used for bullets and impacts. False if none is that close.
	 */
	bool FindMaterialAt(const FVector& Point, FNoolithSurfaceHit& Out, float Tolerance = 5.0f);

	/** The game material at an index (nullptr if none). */
	const FNoolithGameMaterial* GetMaterial(int32 Index);

	/** The index of a game material by name ("objects\\bullet"); INDEX_NONE if there's none. */
	int32 FindMaterial(const FString& Name);

	/**
	 * A list of the pair of two game materials (by index; Kind: NOOLITH_PAIR_*), replacing Out:
	 * false if the two have no pair.
	 */
	bool GetPairList(int32 Index0, int32 Index1, int32 Kind, TArray<FString>& Out);

	/** The game's materials (loaded with the first level); nullptr if gamemtl.xr is missing. */
	const NoolithMaterials* GetMaterials();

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
	bool QueryCell(FCell& Cell, const FVector& Point, float Top, float Bottom, ENoolithSurfaceSkip Skip, FNoolithSurfaceHit& Out);

	FString LevelDir;
	TMap<FIntPoint, TUniquePtr<FCell>> Cells;
	bool bHasMaterials = false;
	int32 DefaultMaterial = INDEX_NONE;

	FString MaterialsFile;
	FNoolithMaterialsPtr Materials{nullptr, &noolith_materials_free};
	TArray<FNoolithGameMaterial> MaterialList; // the handle's materials by index
};
