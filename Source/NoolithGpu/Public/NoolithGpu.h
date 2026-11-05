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
