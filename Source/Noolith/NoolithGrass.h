#pragma once

#include "CoreMinimal.h"
#include "Components/SceneComponent.h"

#include "noolith.h"

#include <memory>

#include "NoolithGrass.generated.h"

class UInstancedStaticMeshComponent;
class UMaterialInterface;
class UStaticMesh;
class FNoolithGrassRequest;

/**
 * A level's grass and other detail objects (levels/<name>/level.details), placed around the camera
 * like X-Ray's detail manager: in blocks of 8 x 8 slots (16 m), generated when the camera comes
 * within noolith.GrassDistance and dropped again when it leaves. Each slot is filled the way the
 * game does it (same random sequences, density maps and scale range), on the level's collision
 * surface found by UNoolithSurfaceSubsystem (so no physics traces are needed).
 *
 * The placement runs on the graphics card (Shaders/NoolithGrass.usf, one thread per slot, a batch
 * of blocks at a time) when it can, and on the CPU otherwise (noolith.GpuGrass 0, or no SM5 card);
 * both give the same instances.
 *
 * Console: noolith.Grass 0|1, noolith.GrassDistance <m> (60), noolith.GrassDensity <m> (0.3, the
 * game's r__detail_density: spacing; bigger = sparser), noolith.GrassShadows 0|1 (shadows from the grass within
 * noolith.GrassShadowDistance, 25 m).
 */
UCLASS()
class NOOLITH_API UNoolithGrassComponent : public USceneComponent
{
	GENERATED_BODY()

public:
	UNoolithGrassComponent();

	/** Loads level.details and the detail meshes. Returns false if the level has none. */
	bool Setup(const FString& LevelDir, const FString& LevelName);

	virtual void TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction) override;
	virtual void OnUnregister() override;

	int32 NumBlocks() const { return Blocks.Num(); }

private:
	struct FBlock
	{
		TArray<TObjectPtr<UInstancedStaticMeshComponent>> Components;
		int32 Instances = 0;
		bool bShadows = false; // its components cast shadows (it is near the camera)
	};
	void BuildBlock(const FIntPoint& Block); // on the CPU
	void AddBlock(const FIntPoint& Block, const TArray<TArray<FTransform>>& PerObject);
	/** Sends the nearest wanted blocks to the graphics card; false if it couldn't. */
	bool StartGpuBatch(const TArray<TPair<float, FIntPoint>>& Wanted);
	void FinishGpuBatch();
	/** Turns shadow casting on for the blocks near the camera and off for the rest. */
	void UpdateShadows(const FVector& Camera);
	void DropBlock(const FIntPoint& Block);
	void ClearBlocks();
	UMaterialInterface* MakeMaterial(const FString& TextureKey, bool bSway);

	std::unique_ptr<NoolithDetails, decltype(&noolith_details_free)> Details{nullptr, &noolith_details_free};

	UPROPERTY(Transient)
	TArray<TObjectPtr<UStaticMesh>> Meshes; // one per detail object (null if it failed)

	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> AllComponents; // keeps the blocks' components alive

	TMap<FIntPoint, FBlock> Blocks;

	// Graphics card placement in flight: its blocks and where their slots start in the batch.
	struct FGpuBlock
	{
		FIntPoint Block;
		int32 FirstSlot = 0;
		int32 NumSlots = 0;
	};
	TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe> GpuRequest;
	TArray<FGpuBlock> GpuBlocks;
	TSet<FIntPoint> Pending;
	bool bGpuFailed = false; // stay on the CPU for this level
	FIntPoint MinSlot = FIntPoint::ZeroValue, MaxSlot = FIntPoint::ZeroValue;
	float AppliedDensity = 0.0f;
};
