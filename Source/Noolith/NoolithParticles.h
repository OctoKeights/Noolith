#pragma once

#include "CoreMinimal.h"
#include "GameFramework/Actor.h"
#include "Subsystems/WorldSubsystem.h"

#include "noolith.h"

#include <memory>

#include "NoolithParticles.generated.h"

class FNoolithGpuParticles;
class UMaterialInstanceDynamic;
class UMaterialInterface;
class UProceduralMeshComponent;
class UStaticMesh;
class UStaticMeshComponent;
class UTextureRenderTarget2D;

/** The level's static triangles around an effect that collides (X-Ray metres), for the core. */
struct FNoolithParticleRegion
{
	float MinX = 0.0f, MinZ = 0.0f, CellSize = 2.0f;
	uint32 DimX = 0, DimZ = 0;
	TArray<float> Triangles; // nine floats a triangle, the level's winding

	/** The C interface's view of it, pointing into Triangles. */
	NoolithParticleRegion View() const
	{
		NoolithParticleRegion R = {};
		R.min_x = MinX;
		R.min_z = MinZ;
		R.cell_size = CellSize;
		R.dim_x = DimX;
		R.dim_z = DimZ;
		R.triangles = Triangles.GetData();
		R.triangle_count = static_cast<size_t>(Triangles.Num() / 9);
		return R;
	}
};

/**
 * The games' particle effects of a world, on the graphics card: owns the simulation (the core's
 * NoolithGpuParticles bookkeeping and FNoolithGpuParticles, Shaders/NoolithParticles.usf), the
 * render target the sprites are written to, and the quad meshes the sprite material
 * (M_NoolithGpuParticle) turns into sprites. Sends each frame's work after the actors have ticked.
 */
UCLASS()
class NOOLITH_API UNoolithParticleSubsystem : public UTickableWorldSubsystem
{
	GENERATED_BODY()

public:
	static UNoolithParticleSubsystem* Get(const UObject* WorldContext);

	virtual void Deinitialize() override;
	virtual void Tick(float DeltaTime) override;
	virtual TStatId GetStatId() const override;

	/** The game's particles.xr, loaded once. */
	std::shared_ptr<NoolithParticleLibrary> GetLibrary();

	/**
	 * The simulation on the graphics card: the core's bookkeeping of its players, for the
	 * noolith_gpu_particles_* calls. bForNewEffect: nullptr if new effects shouldn't use it (no
	 * Shader Model 6, or noolith.GpuParticles 0; they run on the CPU then).
	 */
	NoolithGpuParticles* GetGpu(bool bForNewEffect);

	/** False once the graphics card reports a player has finished (a frame or two late). */
	bool IsGpuPlayerPlaying(uint32 Player) const;

	/** The sprites' render data (replaced when it has to grow). */
	UTextureRenderTarget2D* GetDataTexture() const { return DataTexture; }

	/** A mesh of at least Quads sprites (one per particle slot) for the sprite material. */
	UStaticMesh* GetQuadMesh(uint32 Quads);

	/** M_NoolithGpuParticle (blended) or M_NoolithGpuParticleAdd; nullptr if not created yet. */
	UMaterialInterface* GetSpriteMaterial(bool bAdditive);

	/** The level's triangles in a box around a point, for effects that collide (X-Ray metres). */
	bool GatherRegion(const FVector& Centre, FNoolithParticleRegion& Out);

private:
	void EnsureDataTexture();

	std::unique_ptr<NoolithGpuParticles, decltype(&noolith_gpu_particles_free)> Bookkeeping{nullptr, &noolith_gpu_particles_free};
	TSharedPtr<FNoolithGpuParticles> Gpu; // the graphics card's side (shared: deleted where it was made, so the header needs no definition)
	bool bGpuChecked = false;

	UPROPERTY(Transient)
	TObjectPtr<UTextureRenderTarget2D> DataTexture;

	UPROPERTY(Transient)
	TMap<int32, TObjectPtr<UStaticMesh>> QuadMeshes;

	bool bForceRender = false;
	std::shared_ptr<NoolithParticleLibrary> Library; // the one the bookkeeping plays
};

/**
 * A game particle effect or group (particles.xr, by name, e.g. "zones\\zone_thermal_idle"), played
 * as X-Ray's CParticlesObject plays it: on the graphics card when it can (UNoolithParticleSubsystem),
 * otherwise simulated on the CPU (the core's NoolithParticlePlayer, the same simulation) and drawn as a
 * procedural mesh. Both draw the sprites as CParticleEffect::ParticleRenderStream does (facing the
 * camera, along their path, or with fixed axes). Effects further than noolith.ParticleDistance from
 * the camera pause.
 *
 * Console: noolith.Particles 0|1, noolith.ParticleDistance <m> (150), noolith.PlayParticles <name>,
 * noolith.GpuParticles 0|1.
 */
UCLASS()
class NOOLITH_API ANoolithParticles : public AActor
{
	GENERATED_BODY()

public:
	ANoolithParticles();

	/**
	 * Starts the effect at the actor's transform. bInKeep: stay once it has finished (the level's static
	 * effects, which X-Ray never removes) instead of being destroyed. False if there's no such effect.
	 */
	bool Play(const FString& EffectName, bool bInKeep);
	void Stop(bool bDeferred);

	virtual void Tick(float DeltaSeconds) override;
	virtual void EndPlay(const EEndPlayReason::Type EndPlayReason) override;

	/** The current game's particles.xr, loaded once. */
	static std::shared_ptr<NoolithParticleLibrary> GetLibrary(const UObject* WorldContext);

private:
	void XrayTransform(float M[16]) const;
	uint32 FrameMS(float DeltaSeconds);
	void SetSpritesHidden(bool bHide);
	/** The sprites' material of an effect (its index in the library). */
	UMaterialInstanceDynamic* MakeSpriteMaterial(size_t Effect, bool bGpu);

	// On the graphics card
	bool PlayGpu(const FString& EffectName, uint32 Seed);
	void TickGpu(float DeltaSeconds);
	void UpdateRegion();

	// On the CPU
	bool PlayCpu(const FString& EffectName, uint32 Seed);
	void TickCpu(float DeltaSeconds);
	void DrawCpu();

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TObjectPtr<USceneComponent> Root;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UStaticMeshComponent>> Sprites;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInstanceDynamic>> SpriteMaterials;

	UPROPERTY(Transient)
	TObjectPtr<UTextureRenderTarget2D> AppliedData;

	UPROPERTY(Transient)
	TObjectPtr<UProceduralMeshComponent> Mesh;

	UPROPERTY(Transient)
	TArray<TObjectPtr<UMaterialInterface>> SectionMaterials;

	std::shared_ptr<NoolithParticleLibrary> Library;
	uint32 GpuPlayer = NOOLITH_GPU_NONE; // its player on the graphics card
	std::unique_ptr<NoolithParticlePlayer, decltype(&noolith_particle_player_free)> Player{nullptr, &noolith_particle_player_free}; // or on the CPU
	bool bCollides = false; // it wants the level's triangles around it
	TArray<size_t> SectionEffects; // the CPU mesh's sections' effects
	TArray<int32> SectionVertexCounts;
	FTransform AppliedTransform;
	FVector RegionCentre = FVector(1e30);
	FString Name;
	double CarryMS = 0.0;
	int32 FramesPlayed = 0;
	bool bKeep = false;
	bool bPaused = false;
	bool bFinished = false;
	bool bSpritesHidden = false;
};
