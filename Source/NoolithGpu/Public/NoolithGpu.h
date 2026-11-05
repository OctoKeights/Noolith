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

