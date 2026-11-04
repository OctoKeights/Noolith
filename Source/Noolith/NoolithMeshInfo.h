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
	/** One entry per material slot ("Material<i>"). */
	UPROPERTY(VisibleAnywhere, Category = "Noolith")
	TArray<FNoolithSectionMaterial> Sections;
};
