#pragma once

#include "CoreMinimal.h"
#include "Engine/AssetUserData.h"
#include "NoolithMeshInfo.generated.h"

/** An X-Ray material of one mesh section, as written by the converter (see FNoolithMeshMaterial). */
USTRUCT()
struct FNoolithSectionMaterial
{
	GENERATED_BODY()

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	FString Shader;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	FString Textures;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	int32 Blend = 0;

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	int32 Flags = 0;
};

/**
 * Stored on level meshes imported with noolith.ImportNanite: the X-Ray material of each section,
 * so loading a level makes its runtime materials straight from the asset without reading the
 * .nmesh files again.
 */
UCLASS()
class NOOLITH_API UNoolithMeshInfo : public UAssetUserData
{
	GENERATED_BODY()

public:
	/** Import format: 2 = collision cells without walk-through materials (bushes, grass); 3 = with the
	 *  materials read by id, as level.cform stores them (2 kept some bushes and dropped other surfaces). */
	static constexpr int32 CurrentVersion = 3;

	/** Oldest import still current for the level's drawn meshes (3 only changed collision cells). */
	static constexpr int32 RenderVersion = 2;

	/** Oldest import still current for a mesh of this kind. */
	static constexpr int32 RequiredVersion(bool bCollision) { return bCollision ? CurrentVersion : RenderVersion; }

	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	int32 ImportVersion = 0;

	/** One entry per material slot ("Material<i>"). */
	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TArray<FNoolithSectionMaterial> Sections;
};
