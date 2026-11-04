#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "NoolithLevelActor.generated.h"

class UHierarchicalInstancedStaticMeshComponent;
class UProceduralMeshComponent;
class UStaticMeshComponent;
class ANoolithLamp;
class UStaticMesh;
class UMaterialInterface;
class FJsonObject;
class FJsonValue;

/**
 * A converted X-Ray level built at runtime from ConvertedData/<game>/levels/<name>/level.json:
 * static geometry per grid cell, instanced trees, invisible collision and the level's static lights.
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

	/** A level mesh: the editor-imported (Nanite) asset if there is one, else built at runtime. */
	UStaticMesh* LoadLevelMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials, FString& OutError);
	UStaticMesh* LoadImportedMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials);
	UStaticMesh* LoadImportedCollision(const FString& File);

	void AddCell(const TSharedPtr<FJsonObject>& Cell);
	void AddTree(const TSharedPtr<FJsonObject>& Tree);
	void AddCollision(const FString& File);
	void AddLights(const TArray<TSharedPtr<FJsonValue>>& LightValues);

	FString LevelName;
	FString LevelDir;
	FBox LevelBounds = FBox(ForceInit);
	bool bBuilding = false;

	// Totals for the summary
	int32 Triangles = 0;
	int32 TreeInstances = 0;
	int32 CollisionTriangles = 0;
	int32 Lights = 0;
	int32 Failed = 0;
	int32 ImportedMeshes = 0;
};
