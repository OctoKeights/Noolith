#pragma once

#include "CoreMinimal.h"
#include "Misc/Paths.h"

/**
 * Editor only: which version of NoolithMaterialBuilder made the base materials in
 * Content/Noolith/Materials. CreateBaseMaterials writes it to BaseMaterials.version when it's done;
 * the editor rebuilds the materials at startup only when that file says an older version (so a
 * normal start loads and changes nothing). Bump it whenever a base material changes.
 */
namespace NoolithBaseMaterials
{
	constexpr int32 Version = 17;

	inline FString VersionFile()
	{
		return FPaths::Combine(FPaths::ProjectContentDir(), TEXT("Noolith"), TEXT("Materials"), TEXT("BaseMaterials.version"));
	}
}
