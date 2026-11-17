#pragma once

#include "CoreMinimal.h"

// The C interface's types only: this module calls none of the core's functions (and so carries
// no copy of it); the Noolith module hands it the core's work and takes back the results.
#include "noolith.h"

#include <atomic>

/** True when the graphics card can do the texture enhance pass (and noolith.GpuTextures is on). */
NOOLITHGPU_API bool NoolithGpuTexturesAvailable();

/** The enhance pass's result: the top mip's size and the mip chain, mip-major as in .ntex. */
struct FNoolithGpuTextureResult
{
	uint32 Width = 0, Height = 0;
	TArray<NoolithNtexMip> Mips;
	TArray<uint8> Data;
};

/**
 * The converter's texture enhance pass on the graphics card: upscale, sharpen and contrast, mips and
 * block compression (Shaders/NoolithTextures.usf). Callable from any thread; blocks until done.
 * Returns false if the graphics card isn't available (the converter then does it on the CPU).
 */
NOOLITHGPU_API bool NoolithGpuEnhanceTexture(const NoolithGpuTextureJob& Job, FNoolithGpuTextureResult& Result);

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

class FTextureRenderTargetResource;

/** True when particle effects can run on the graphics card (Shader Model 6, and noolith.GpuParticles on). */
NOOLITHGPU_API bool NoolithGpuParticlesAvailable();

/**
 * The games' particle effects simulated on the graphics card (Shaders/NoolithParticles.usf): the
 * players (effects and groups being played), their emitters and particles live in buffers there.
 * What each frame sends (the core's NoolithGpuParticles bookkeeping: the writes, the commands, the
 * players to run, the tables when they change) goes in one batch; the sprites come out in a float
 * render target that the sprite material (M_NoolithGpuParticle) reads. Game thread only.
 */
class NOOLITHGPU_API FNoolithGpuParticles
{
public:
	FNoolithGpuParticles();
	~FNoolithGpuParticles();
	FNoolithGpuParticles(const FNoolithGpuParticles&) = delete;
	FNoolithGpuParticles& operator=(const FNoolithGpuParticles&) = delete;

	/** Sends a frame's work (copied: its lists live in the core until its next flush). */
	void Run(const NoolithGpuParticleFrame& Frame, FTextureRenderTargetResource* Target);

	/** A frame with nothing to run: only the card's report on the players is read. */
	void Poll();

	/**
	 * False once the graphics card reports the player has finished (a frame or two late).
	 * CreatedFrame: the frame it was made in (noolith_gpu_particles_created_frame; 0: none).
	 */
	bool IsPlaying(uint32 Player, uint64 CreatedFrame) const;

private:
	struct FImpl;
	TUniquePtr<FImpl> Impl;
};
