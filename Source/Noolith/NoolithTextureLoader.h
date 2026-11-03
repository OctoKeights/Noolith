#pragma once

#include "CoreMinimal.h"

class UTexture;

/**
 * Builds Unreal textures at runtime from Noolith .ntex files written by NoolithConverter.
 * Works in the editor and in packaged builds: no editor import or cooking involved.
 *
 * The file layout is defined in Converter/NoolithData/include/NoolithData/Texture.h.
 * Keep the two in sync.
 */
class NOOLITH_API FNoolithTextureLoader
{
public:
	/** Loads a .ntex file. Returns nullptr and fills OutError on failure. */
	static UTexture* LoadFromFile(const FString& FilePath, FString& OutError, UObject* Outer = nullptr);

	/** Builds a texture from .ntex bytes already in memory. */
	static UTexture* LoadFromMemory(const uint8* Data, int64 Size, const FString& DebugName, FString& OutError, UObject* Outer = nullptr);
};
