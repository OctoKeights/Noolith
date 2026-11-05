#pragma once

#include "CoreMinimal.h"
#include "Components/SceneComponent.h"

#include <memory>

#include "NoolithGrass.generated.h"

class UInstancedStaticMeshComponent;
class UMaterialInterface;
class UStaticMesh;

namespace noolith
{
class DetailData;
}

/**
 * A level's grass and other detail objects (levels/<name>/level.details), placed around the camera
 * like X-Ray's detail manager: in blocks of 8 x 8 slots (16 m), generated when the camera comes
 * within noolith.GrassDistance and dropped again when it leaves. Each slot is filled the way the
 * game does it (same random sequences, density maps and scale range), on the level's collision
 * surface found by UNoolithSurfaceSubsystem (so no physics traces are needed).
 *
 * Console: noolith.Grass 0|1, noolith.GrassDistance <m> (60), noolith.GrassDensity <m> (0.3, the
 * game's r__detail_density: spacing; bigger = sparser), noolith.GrassShadows 0|1.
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
	};
	void BuildBlock(const FIntPoint& Block);
	void DropBlock(const FIntPoint& Block);
	void ClearBlocks();
	UMaterialInterface* MakeMaterial(const FString& TextureKey, bool bSway);

	std::shared_ptr<noolith::DetailData> Details;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UStaticMesh>> Meshes; // one per detail object (null if it failed)

	UPROPERTY(Transient)
	TArray<TObjectPtr<UInstancedStaticMeshComponent>> AllComponents; // keeps the blocks' components alive

	TMap<FIntPoint, FBlock> Blocks;
	FIntPoint MinSlot = FIntPoint::ZeroValue, MaxSlot = FIntPoint::ZeroValue;
	float AppliedDensity = 0.0f;
	bool bAppliedShadows = false;
};
