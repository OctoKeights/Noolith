#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"

#include <memory>

#include "NoolithParticles.generated.h"

class UMaterialInterface;
class UProceduralMeshComponent;

namespace noolith
{
class ParticleLibrary;
class ParticlePlayer;
}

/**
 * A game particle effect or group (particles.xr, by name, e.g. "zones\\zone_thermal_idle"), simulated
 * like X-Ray (NoolithData/Particles.h) and drawn as camera-facing sprites in a procedural mesh,
 * one section per effect with its texture and blend (M_NoolithParticle / M_NoolithParticleAdd).
 * Effects further than noolith.ParticleDistance from the camera pause.
 *
 * Console: noolith.Particles 0|1, noolith.ParticleDistance <m> (150), noolith.PlayParticles <name>.
 */
UCLASS()
class NOOLITH_API ANoolithParticles : public AActor
{
	GENERATED_BODY()

public:
	ANoolithParticles();

	/** Starts the effect at the actor's transform. Returns false if the game has no such effect. */
	bool Play(const FString& EffectName, bool bLoop);
	void Stop(bool bDeferred);

	virtual void Tick(float DeltaSeconds) override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

	/** The current game's particles.xr, loaded once. */
	static std::shared_ptr<noolith::ParticleLibrary> GetLibrary(const UObject* WorldContext);

private:
	void UpdateTransform();
	void Draw();

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<UProceduralMeshComponent> Mesh;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInterface>> SectionMaterials;

	std::shared_ptr<noolith::ParticleLibrary> Library;
	std::shared_ptr<noolith::ParticlePlayer> Player;
	TArray<int32> SectionVertexCounts;
	TArray<bool> SectionHidden; // distortion effects: not drawn
	FTransform AppliedTransform;
	FString Name;
	bool bLoop = false;
	bool bPaused = false;
};
