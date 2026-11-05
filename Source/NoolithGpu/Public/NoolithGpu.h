#pragma once

#include "CoreMinimal.h"
#include "NoolithData/TextureEnhance.h"

#include <atomic>

/** True when the graphics card can do the texture enhance pass (and noolith.GpuTextures is on). */
NOOLITHGPU_API bool NoolithGpuTexturesAvailable();

/**
 * The converter's texture enhance pass on the graphics card: upscale, sharpen and contrast, mips and
 * block compression (Shaders/NoolithTextures.usf). Callable from any thread; blocks until done.
 * Returns false if the graphics card isn't available (the converter then does it on the CPU).
 */
NOOLITHGPU_API bool NoolithGpuEnhanceTexture(const noolith::GpuTextureJob& Job, noolith::GpuTextureResult& Result);

/** One grass or detail instance placed on the graphics card. */
struct FNoolithGrassInstance
{
	FVector3f Position; // Unreal cm, on the ground
	float Yaw;          // radians
	float Scale;
	uint32 Object;      // detail object index
};

/** A batch of detail slots to place (built by UNoolithGrassComponent). */
struct FNoolithGrassJob
{
	TArray<FUintVector4> Slots;    // 6 per slot (layout in Shaders/NoolithGrass.usf)
	TArray<FVector2f> Scales;      // per detail object: min, max scale
	TArray<FVector4f> Triangles;   // 3 per triangle, X-Ray metres (solid ground only)
	TArray<int32> Dither;          // 256
	uint32 DSize = 7;              // ceil(2 m / density)
	float Jitter = 0.3f / 1.7f;    // density / 1.7
	float HeightScale = 1.0f;
};

/** A placement running on the graphics card. Poll from the game thread until done. */
class FNoolithGrassRequest
{
public:
	FNoolithGrassRequest() = default;
	NOOLITHGPU_API ~FNoolithGrassRequest(); // out of line: the readbacks are only complete in the .cpp
	bool IsDone() const { return bDone.load(); }
	bool Succeeded() const { return bOk; }
	/** Per slot of the job, in order: its instances. */
	TArray<TArray<FNoolithGrassInstance>> Instances;

	// Internal
	FNoolithGrassJob Job;
	std::atomic<bool> bDone{false};
	bool bOk = false;
	bool bReadbackQueued = false;
	TUniquePtr<class FRHIGPUBufferReadback> CountsReadback;
	TUniquePtr<class FRHIGPUBufferReadback> InstancesReadback;
	uint32 Capacity = 0;
	double StartTime = 0.0;
};

/** Starts placing a batch of slots on the graphics card (game thread). nullptr if not available. */
NOOLITHGPU_API TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe> NoolithGpuPlaceGrass(FNoolithGrassJob&& Job);

/** Checks a running placement (game thread, every frame); IsDone() turns true when the results are in. */
NOOLITHGPU_API void NoolithGpuPollGrass(const TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe>& Request);

/** True when grass can be placed on the graphics card (and noolith.GpuGrass is on). */
NOOLITHGPU_API bool NoolithGpuGrassAvailable();

// ---- Particles ----------------------------------------------------------------------------------

#include <memory>

namespace noolith
{
class ParticleLibrary;
namespace gpu
{
struct ParticlePlayerLayout;
struct ParticleCollisionRegion;
}
}
class FTextureRenderTargetResource;

/** True when particle effects can run on the graphics card (Shader Model 6, and noolith.GpuParticles on). */
NOOLITHGPU_API bool NoolithGpuParticlesAvailable();

/**
 * The games' particle effects simulated on the graphics card (Shaders/NoolithParticles.usf): the
 * players (effects and groups being played), their emitters and particles live in buffers there,
 * and each frame's commands (move, play, stop, advance) go in one batch; the sprites come out in a
 * float render target that the sprite material (M_NoolithGpuParticle) reads. Game thread only.
 */
class NOOLITHGPU_API FNoolithGpuParticles
{
public:
	FNoolithGpuParticles();
	~FNoolithGpuParticles();
	FNoolithGpuParticles(const FNoolithGpuParticles&) = delete;
	FNoolithGpuParticles& operator=(const FNoolithGpuParticles&) = delete;

	/** The game's particles.xr (uploaded with the next Flush). */
	void SetLibrary(std::shared_ptr<const noolith::ParticleLibrary> Library);

	/** Allocates a player for an effect or group; false if there's no such name. */
	bool CreatePlayer(const FString& Name, uint32 Seed, noolith::gpu::ParticlePlayerLayout& Out);
	void DestroyPlayer(const noolith::gpu::ParticlePlayerLayout& Layout);

	/** Queues a command (noolith::gpu::CMD_* bits; one per player per frame, merged). M: X-Ray Fmatrix rows. */
	void Command(uint32 Player, uint32 Ops, uint32 MS, const float M[16], const FVector3f& Velocity);

	/** The level's triangles around a player, for its effects that collide (nullptr: none). */
	void SetRegion(const noolith::gpu::ParticlePlayerLayout& Layout, const noolith::gpu::ParticleCollisionRegion* Region);

	/** False once the graphics card reports the player has finished (a frame or two late). */
	bool IsPlaying(uint32 Player) const;

	/** Particle slots in use (the render target needs SlotCount() * 6 texels, 4096 wide). */
	uint32 SlotCount() const;

	/** Sends the frame's work. bForceRender: the target is new, write every sprite. */
	void Flush(FTextureRenderTargetResource* Target, bool bForceRender);

private:
	struct FImpl;
	TUniquePtr<FImpl> Impl;
};
