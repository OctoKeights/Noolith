#pragma once

#include "CoreMinimal.h"
#include "MeshDescription.h"

class UStaticMesh;
class UMaterialInterface;

/** One material slot of a Noolith mesh, as written by the converter. */
struct FNoolithMeshMaterial
{
	FString Shader;    // X-Ray shader, e.g. "models\model"
	FString Textures;  // texture keys, comma-separated; the first is the base colour
	uint32 Blend = 0;  // 0 opaque, 1 masked, 2 translucent
	uint32 Flags = 0;  // 1 = two-sided
};

struct FNoolithMeshBone
{
	FString Name;
	int32 Parent = INDEX_NONE;
	FTransform BindLocal; // relative to the parent
};

struct FNoolithMeshSection
{
	uint32 FirstIndex = 0;
	uint32 IndexCount = 0;
	uint32 MaterialIndex = 0;
};

/** Up to four bones moving a vertex of a skinned mesh (indices into FNoolithMeshData::Bones). */
struct FNoolithSkinWeight
{
	uint16 Bones[4] = {0, 0, 0, 0};
	uint8 Weights[4] = {255, 0, 0, 0}; // sum 255
};

/** A parsed .nmesh file (layout in Converter/NoolithData/include/NoolithData/Mesh.h). */
struct NOOLITH_API FNoolithMeshData
{
	uint32 Flags = 0;
	TArray<FVector3f> Positions;
	TArray<FVector3f> Normals;
	TArray<FVector4f> Tangents; // w = binormal sign
	TArray<FVector2f> UV0;
	TArray<FVector2f> UV1;
	TArray<FColor> Colors;
	TArray<FNoolithSkinWeight> Skin; // per vertex, skinned meshes only
	TArray<uint32> Indices;
	TArray<FNoolithMeshSection> Sections;
	TArray<FNoolithMeshMaterial> Materials;
	TArray<FNoolithMeshBone> Bones;
	FBox3f Bounds = FBox3f(ForceInit);

	bool IsSkinned() const { return (Flags & 1u) != 0; }
	bool IsCollisionOnly() const { return (Flags & 8u) != 0; }

	/** Parses .nmesh bytes. Returns false and fills OutError on failure. */
	bool Parse(const uint8* Data, int64 Size, FString& OutError);
	bool LoadFromFile(const FString& FilePath, FString& OutError);
};

/** A mesh read and turned into a mesh description off the game thread (FNoolithMeshLoader::PrepareMesh). */
struct NOOLITH_API FNoolithPreparedMesh
{
	FNoolithMeshData Data;
	FMeshDescription Description;
	FString Error; // why it couldn't be prepared; empty when it was
};

/**
 * Builds Unreal objects from converted Noolith meshes at runtime (works in packaged builds).
 * Skinned meshes are built as static meshes in their bind pose for now.
 */
class NOOLITH_API FNoolithMeshLoader
{
public:
	/**
	 * Builds a render-only UStaticMesh. Materials[i] fills slot i (nullptr = engine default).
	 * Returns nullptr and fills OutError on failure.
	 */
	static UStaticMesh* BuildStaticMesh(const FNoolithMeshData& Mesh, const TArray<UMaterialInterface*>& Materials,
		const FString& DebugName, UObject* Outer, FString& OutError);
	/** The same from a mesh description already filled (FillMeshDescription, e.g. by PrepareMesh). */
	static UStaticMesh* BuildStaticMesh(const FNoolithMeshData& Mesh, const FMeshDescription& Description,
		const TArray<UMaterialInterface*>& Materials, const FString& DebugName, UObject* Outer, FString& OutError);

	/**
	 * Reads a .nmesh file and fills its mesh description: the part of building a mesh that touches
	 * no Unreal object, so it can run on any thread while the game thread does the rest.
	 */
	static bool PrepareMesh(const FString& FilePath, FNoolithPreparedMesh& Out);

	/**
	 * Fills a mesh description (static mesh attributes) with the mesh: one polygon group per
	 * section, named SlotName(section). Used by BuildStaticMesh and the editor's Nanite import.
	 */
	static bool FillMeshDescription(const FNoolithMeshData& Mesh, FMeshDescription& Description, FString& OutError);

	/** Material slot name of section i: "Material<i>". */
	static FName SlotName(int32 SectionIndex);
};
