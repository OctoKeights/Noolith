#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "NoolithPhysics.h"
#include "NoolithAnomalies.h"
#include "NoolithItems.h"
#include "NoolithLevelActor.generated.h"

class UHierarchicalInstancedStaticMeshComponent;
class UInstancedStaticMeshComponent;
class UBoxComponent;
class UNoolithGrassComponent;
class ANoolithParticles;
class ANoolithAnimatedModel;
struct FNoolithPlacement;
struct FNoolithPreparedMesh;
class UProceduralMeshComponent;
class UStaticMeshComponent;
class ANoolithLamp;
class UStaticMesh;
class UMaterialInterface;
class FJsonObject;
class FJsonValue;

/**
 * A converted X-Ray level built at runtime from ConvertedData/<game>/levels/<name>/level.json:
 * static geometry per grid cell, instanced trees, invisible collision and the level's static lights,
 * plus, from the level's own files: props and the player start (level.spawn), grass
 * (level.details, UNoolithGrassComponent), static particle effects (level.ps_static) and the
 * surface materials and sounds (UNoolithSurfaceSubsystem, UNoolithSoundSubsystem).
 */
UCLASS()
class NOOLITH_API ANoolithLevelActor : public AActor
{
	GENERATED_BODY()

public:
	ANoolithLevelActor();

	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

	/**
	 * Starts building the level, spread over frames with progress on screen and in the Output Log.
	 * Returns false and fills OutError if the level can't be read. OnBuilt runs when it's finished
	 * (not if the actor is destroyed first).
	 */
	bool BuildLevel(const FString& LevelName, FString& OutError, TFunction<void(ANoolithLevelActor&)> OnBuilt = nullptr);

	/** True while BuildLevel is still adding geometry. */
	UFUNCTION(BlueprintPure, Category = "Noolith")
	bool IsBuilding() const { return bBuilding; }

	UFUNCTION(BlueprintPure, Category = "Noolith")
	FString GetLevelName() const { return LevelName; }

	/** The level's lamps (Unreal lights made from the game's static lights). */
	UFUNCTION(BlueprintPure, Category = "Noolith")
	TArray<ANoolithLamp*> GetLamps() const
	{
		TArray<ANoolithLamp*> Out;
		for (ANoolithLamp* Lamp : Lamps)
		{
			Out.Add(Lamp);
		}
		return Out;
	}

	/** Bounds of the level geometry (world space). */
	UFUNCTION(BlueprintPure, Category = "Noolith")
	FBox GetLevelBounds() const { return LevelBounds; }

	/** Where the game starts the player on this level (the "actor" in level.spawn). */
	bool GetPlayerStart(FVector& OutLocation, float& OutYaw) const
	{
		OutLocation = PlayerStart;
		OutYaw = PlayerStartYaw;
		return bHasPlayerStart;
	}

	/**
	 * The level was built without its people and monsters, left to the game's A-Life simulation
	 * (UNoolithScriptSubsystem). AddLevelPeople places them where the game starts them instead
	 * (when the simulation couldn't start after all).
	 */
	bool LeftPeopleToALife() const { return bPeopleFromALife; }
	void AddLevelPeople();

private:
	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UStaticMeshComponent>> CellComponents;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UHierarchicalInstancedStaticMeshComponent>> TreeComponents;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UProceduralMeshComponent>> CollisionComponents;

	UPROPERTY(Transient)
	TArray<TObjectPtr<ANoolithLamp>> Lamps;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> PropComponents;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UBoxComponent>> PropColliders;

	UPROPERTY(Transient)
	TObjectPtr<UNoolithGrassComponent> Grass;

	UPROPERTY(Transient)
	TArray<TObjectPtr<ANoolithParticles>> Particles;

	/** Skinned spawn objects with motions (stalkers, monsters, animated props), playing their idle. */
	UPROPERTY(Transient)
	TArray<TObjectPtr<ANoolithAnimatedModel>> AnimatedModels;

	/** Loose objects the physics moves: boxes, barrels, doors, hanging lamps (noolith.Physics). */
	UPROPERTY(Transient)
	TArray<TObjectPtr<ANoolithPhysicObject>> PhysicObjects;

	/** A level mesh: the editor-imported (Nanite) asset if there is one, else built at runtime. */
	UStaticMesh* LoadLevelMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials, FString& OutError,
		const FNoolithPreparedMesh* Prepared = nullptr);
	UStaticMesh* LoadImportedMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials);
	UStaticMesh* LoadImportedCollision(const FString& File);

	/** Prepared: the cell's mesh read and its mesh description filled on a worker thread, or null. */
	void AddCell(const TSharedPtr<FJsonObject>& Cell, const FNoolithPreparedMesh* Prepared);
	/** Terrain triplanar scale and the cell's water as its own component (no shadow): see AddCell. */
	void FinishCellMaterials(const FString& File, UStaticMeshComponent* Component, const TArray<UMaterialInterface*>& SectionMaterials);
	void AddTree(const TSharedPtr<FJsonObject>& Tree);
	void AddCollision(const FString& File);
	/** True once every collision cell AddCollision started cooking (on worker threads) has its collision. */
	bool IsCollisionCooked() const;
	void AddLights(const TArray<TSharedPtr<FJsonValue>>& LightValues);

	/** A placed prop type: one model, all its instances. */
	struct FPropGroup
	{
		FString Mesh; // relative to the game data folder, without .nmesh
		TArray<FTransform> Instances;
	};
	/** A physic object or hanging lamp of level.spawn (X-Ray's CSE_ALifeObjectPhysic, CSE_ALifeObjectHangingLamp). */
	struct FPhysicSpawn
	{
		FString Model;
		FTransform Transform;
		FNoolithShellSettings Settings;
		bool bAwake = false;    // CSE_PHSkeleton::flActive: moving from the start
		bool bSimulate = true;  // a lamp without its physics flag hangs still
		TSharedPtr<FNoolithHangingLampState> Lamp;
	};
	/** Reads level.spawn: the player start, the props grouped by model, and the physic objects (PhysicSpawns). */
	TArray<FPropGroup> ReadSpawn();
	void AddProps(const FPropGroup& Group);
	void AddPhysicObject(const FPhysicSpawn& Spawn);
	TArray<FPhysicSpawn> PhysicSpawns;
	/** The level's own inventory items (level.spawn), handed to the items subsystem when built. */
	TArray<FNoolithLevelItem> LevelItems;
	/** The level's anomalies (level.spawn), handed to the anomalies subsystem when built. */
	TArray<FNoolithLevelZone> LevelZones;
	void AddGrass();
	/** Removes Unreal's own ground (template floor, plane, landscape) from the map the level loads into. */
	void RemoveMapGround();
	void AddParticles();
	void AddPerson(const FNoolithPlacement& Placement);

	FString LevelName;
	FString LevelDir;
	TSet<TObjectPtr<UMaterialInterface>> TerrainScaled; // terrain materials whose UV scale is set
	FBox LevelBounds = FBox(ForceInit);
	bool bBuilding = false;
	FVector PlayerStart = FVector::ZeroVector;
	float PlayerStartYaw = 0.0f;
	bool bHasPlayerStart = false;
	bool bPeopleFromALife = false;

	// Totals for the summary
	int32 Triangles = 0;
	int32 TreeInstances = 0;
	int32 CollisionTriangles = 0;
	int32 Lights = 0;
	int32 Props = 0;
	int32 People = 0;
	int32 Failed = 0;
	int32 ImportedMeshes = 0;
};
