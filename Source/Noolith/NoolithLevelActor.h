#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "NoolithLevelActor.generated.h"

class UHierarchicalInstancedStaticMeshComponent;
class UProceduralMeshComponent;
class UStaticMeshComponent;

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

	/** Builds the level. Returns false and fills OutError on failure. */
	bool BuildLevel(const FString& LevelName, FString& OutError);

	UFUNCTION(BlueprintPure, Category = "Noolith")
	FString GetLevelName() const { return LevelName; }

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

	FString LevelName;
	FBox LevelBounds = FBox(ForceInit);
};
