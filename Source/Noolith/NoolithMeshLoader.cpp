#include "NoolithMeshLoader.h"
#include "NoolithLog.h"
#include "NoolithProgress.h"

#include "Engine/StaticMesh.h"
#include "Materials/MaterialInterface.h"
#include "MeshDescription.h"
#include "Misc/FileHelper.h"
#include "StaticMeshAttributes.h"

namespace NoolithNmesh
{
	constexpr uint32 Magic = 0x48534D4E; // "NMSH"
	constexpr uint32 Version = 1;

#pragma pack(push, 1)
	struct FHeader
	{
		uint32 Magic;
		uint32 Version;
		uint32 Flags;
		uint32 VertexCount;
		uint32 IndexCount;
		uint32 SectionCount;
		uint32 MaterialCount;
		uint32 BoneCount;
		float BoundsMin[3];
		float BoundsMax[3];
		uint32 Reserved[2];
	};

	struct FVertex
	{
		float Position[3];
		float Normal[3];
		float Tangent[4];
		float UV0[2];
		float UV1[2];
		uint8 Color[4];
	};
#pragma pack(pop)

	static_assert(sizeof(FHeader) == 64, "FHeader must match NmeshHeader");
	static_assert(sizeof(FVertex) == 60, "FVertex must match NmeshVertex");

	/** Bounds-checked reader. */
	struct FReader
	{
		const uint8* Data;
		int64 Size;
		int64 Pos = 0;
		bool bOk = true;

		bool Read(void* Out, int64 Bytes)
		{
			if (!bOk || Bytes < 0 || Pos + Bytes > Size)
			{
				bOk = false;
				return false;
			}
			FMemory::Memcpy(Out, Data + Pos, Bytes);
			Pos += Bytes;
			return true;
		}

		template <typename T>
		T Get()
		{
			T Value{};
			Read(&Value, sizeof(T));
			return Value;
		}

		FString String()
		{
			const uint16 Length = Get<uint16>();
			if (!bOk || Pos + Length > Size)
			{
				bOk = false;
				return FString();
			}
			const FUTF8ToTCHAR Converted(reinterpret_cast<const ANSICHAR*>(Data + Pos), Length);
			FString Result(Converted.Length(), Converted.Get());
			Pos += Length;
			return Result;
		}
	};
}

bool FNoolithMeshData::LoadFromFile(const FString& FilePath, FString& OutError)
{
	TArray64<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FilePath))
	{
		OutError = FString::Printf(TEXT("cannot read %s"), *FilePath);
		return false;
	}
	return Parse(Bytes.GetData(), Bytes.Num(), OutError);
}

bool FNoolithMeshData::Parse(const uint8* Data, int64 Size, FString& OutError)
{
	using namespace NoolithNmesh;
	FReader R{Data, Size};

	FHeader Header;
	if (!R.Read(&Header, sizeof(Header)) || Header.Magic != Magic)
	{
		OutError = TEXT("not a .nmesh file");
		return false;
	}
	if (Header.Version != Version)
	{
		OutError = FString::Printf(TEXT("unsupported .nmesh version %u (expected %u); reconvert the game data"), Header.Version, Version);
		return false;
	}
	if (Header.VertexCount > 50'000'000u || Header.IndexCount > 150'000'000u || Header.SectionCount > 65536u)
	{
		OutError = TEXT("unreasonable mesh size");
		return false;
	}

	Flags = Header.Flags;
	Bounds = FBox3f(FVector3f(Header.BoundsMin[0], Header.BoundsMin[1], Header.BoundsMin[2]),
		FVector3f(Header.BoundsMax[0], Header.BoundsMax[1], Header.BoundsMax[2]));

	const int32 VertexCount = static_cast<int32>(Header.VertexCount);
	Positions.SetNumUninitialized(VertexCount);
	Normals.SetNumUninitialized(VertexCount);
	Tangents.SetNumUninitialized(VertexCount);
	UV0.SetNumUninitialized(VertexCount);
	UV1.SetNumUninitialized(VertexCount);
	Colors.SetNumUninitialized(VertexCount);
	for (int32 i = 0; i < VertexCount; ++i)
	{
		FVertex V;
		if (!R.Read(&V, sizeof(V)))
		{
			break;
		}
		Positions[i] = FVector3f(V.Position[0], V.Position[1], V.Position[2]);
		Normals[i] = FVector3f(V.Normal[0], V.Normal[1], V.Normal[2]);
		Tangents[i] = FVector4f(V.Tangent[0], V.Tangent[1], V.Tangent[2], V.Tangent[3]);
		UV0[i] = FVector2f(V.UV0[0], V.UV0[1]);
		UV1[i] = FVector2f(V.UV1[0], V.UV1[1]);
		Colors[i] = FColor(V.Color[0], V.Color[1], V.Color[2], V.Color[3]);
	}

	Skin.Reset();
	if (Flags & 1u)
	{
		// Skin weights: static meshes are built in bind pose and ignore them; skeletal meshes
		// (FNoolithSkeletalMeshBuilder) use them.
		Skin.SetNumUninitialized(VertexCount);
		static_assert(sizeof(FNoolithSkinWeight) == 12, "nmesh skin layout");
		R.Read(Skin.GetData(), static_cast<int64>(VertexCount) * 12);
	}

	Indices.SetNumUninitialized(static_cast<int32>(Header.IndexCount));
	R.Read(Indices.GetData(), static_cast<int64>(Header.IndexCount) * sizeof(uint32));

	// .nmesh keeps X-Ray's triangle order: Direct3D front faces, clockwise as seen from the
	// front. Unreal treats the opposite order as front-facing, so reverse every triangle here.
	// Every user of FNoolithMeshData (static meshes, level cells, trees, collision) gets
	// Unreal's winding from this one place.
	for (int32 i = 0; i + 2 < Indices.Num(); i += 3)
	{
		Swap(Indices[i + 1], Indices[i + 2]);
	}

	Sections.SetNum(static_cast<int32>(Header.SectionCount));
	for (FNoolithMeshSection& S : Sections)
	{
		S.FirstIndex = R.Get<uint32>();
		S.IndexCount = R.Get<uint32>();
		S.MaterialIndex = R.Get<uint32>();
	}

	Materials.SetNum(static_cast<int32>(Header.MaterialCount));
	for (FNoolithMeshMaterial& M : Materials)
	{
		M.Shader = R.String();
		M.Textures = R.String();
		M.Blend = R.Get<uint32>();
		M.Flags = R.Get<uint32>();
	}

	Bones.SetNum(static_cast<int32>(Header.BoneCount));
	for (FNoolithMeshBone& B : Bones)
	{
		B.Name = R.String();
		B.Parent = R.Get<int32>();
		float P[3], Q[4];
		R.Read(P, sizeof(P));
		R.Read(Q, sizeof(Q));
		B.BindLocal = FTransform(FQuat(Q[0], Q[1], Q[2], Q[3]), FVector(P[0], P[1], P[2]));
	}

	if (!R.bOk)
	{
		OutError = TEXT("truncated .nmesh file");
		return false;
	}

	for (const FNoolithMeshSection& S : Sections)
	{
		if (static_cast<uint64>(S.FirstIndex) + S.IndexCount > static_cast<uint64>(Indices.Num()) ||
			S.MaterialIndex >= static_cast<uint32>(FMath::Max(1, Materials.Num())))
		{
			OutError = TEXT("section out of range");
			return false;
		}
	}
	for (uint32 Index : Indices)
	{
		if (Index >= static_cast<uint32>(VertexCount))
		{
			OutError = TEXT("index out of range");
			return false;
		}
	}
	return true;
}

bool FNoolithMeshLoader::FillMeshDescription(const FNoolithMeshData& Mesh, FMeshDescription& Description, FString& OutError)
{
	if (Mesh.Positions.Num() == 0 || Mesh.Indices.Num() < 3)
	{
		OutError = TEXT("empty mesh");
		return false;
	}

	FStaticMeshAttributes Attributes(Description);
	Attributes.Register();

	TVertexAttributesRef<FVector3f> Positions = Attributes.GetVertexPositions();
	TVertexInstanceAttributesRef<FVector3f> Normals = Attributes.GetVertexInstanceNormals();
	TVertexInstanceAttributesRef<FVector3f> Tangents = Attributes.GetVertexInstanceTangents();
	TVertexInstanceAttributesRef<float> BinormalSigns = Attributes.GetVertexInstanceBinormalSigns();
	TVertexInstanceAttributesRef<FVector2f> UVs = Attributes.GetVertexInstanceUVs();
	TVertexInstanceAttributesRef<FVector4f> Colors = Attributes.GetVertexInstanceColors();
	TPolygonGroupAttributesRef<FName> SlotNames = Attributes.GetPolygonGroupMaterialSlotNames();
	UVs.SetNumChannels(2);

	const int32 VertexCount = Mesh.Positions.Num();
	Description.ReserveNewVertices(VertexCount);
	Description.ReserveNewVertexInstances(VertexCount);
	Description.ReserveNewTriangles(Mesh.Indices.Num() / 3);
	Description.ReserveNewPolygonGroups(Mesh.Sections.Num());

	TArray<FVertexInstanceID> InstanceIds;
	InstanceIds.SetNumUninitialized(VertexCount);
	for (int32 i = 0; i < VertexCount; ++i)
	{
		const FVertexID V = Description.CreateVertex();
		Positions[V] = Mesh.Positions[i];
		const FVertexInstanceID VI = Description.CreateVertexInstance(V);
		Normals[VI] = Mesh.Normals[i];
		Tangents[VI] = FVector3f(Mesh.Tangents[i].X, Mesh.Tangents[i].Y, Mesh.Tangents[i].Z);
		BinormalSigns[VI] = Mesh.Tangents[i].W;
		UVs.Set(VI, 0, Mesh.UV0[i]);
		UVs.Set(VI, 1, Mesh.UV1[i]);
		Colors[VI] = FVector4f(FLinearColor(Mesh.Colors[i]));
		InstanceIds[i] = VI;
	}

	for (int32 SectionIndex = 0; SectionIndex < Mesh.Sections.Num(); ++SectionIndex)
	{
		const FNoolithMeshSection& Section = Mesh.Sections[SectionIndex];
		const FPolygonGroupID Group = Description.CreatePolygonGroup();
		SlotNames[Group] = SlotName(SectionIndex);

		for (uint32 i = 0; i + 2 < Section.IndexCount; i += 3)
		{
			const uint32 A = Mesh.Indices[Section.FirstIndex + i];
			const uint32 B = Mesh.Indices[Section.FirstIndex + i + 1];
			const uint32 C = Mesh.Indices[Section.FirstIndex + i + 2];
			if (A == B || B == C || A == C)
			{
				continue; // degenerate
			}
			const FVertexInstanceID Triangle[3] = {InstanceIds[A], InstanceIds[B], InstanceIds[C]};
			Description.CreateTriangle(Group, MakeArrayView(Triangle, 3));
		}
	}
	return true;
}

FName FNoolithMeshLoader::SlotName(int32 SectionIndex)
{
	return FName(*FString::Printf(TEXT("Material%d"), SectionIndex));
}

UStaticMesh* FNoolithMeshLoader::BuildStaticMesh(const FNoolithMeshData& Mesh, const TArray<UMaterialInterface*>& Materials,
	const FString& DebugName, UObject* Outer, FString& OutError)
{
	FMeshDescription Description;
	{
		const FNoolithLoadTimer Timer(TEXT("mesh: build - mesh description"));
		if (!FillMeshDescription(Mesh, Description, OutError))
		{
			return nullptr;
		}
	}
	return BuildStaticMesh(Mesh, Description, Materials, DebugName, Outer, OutError);
}

bool FNoolithMeshLoader::PrepareMesh(const FString& FilePath, FNoolithPreparedMesh& Out)
{
	if (!Out.Data.LoadFromFile(FilePath, Out.Error))
	{
		return false;
	}
	const FNoolithLoadTimer Timer(TEXT("mesh: build - mesh description (worker threads)"));
	return FillMeshDescription(Out.Data, Out.Description, Out.Error);
}

UStaticMesh* FNoolithMeshLoader::BuildStaticMesh(const FNoolithMeshData& Mesh, const FMeshDescription& Description,
	const TArray<UMaterialInterface*>& Materials, const FString& DebugName, UObject* Outer, FString& OutError)
{
	UObject* const OuterObject = Outer ? Outer : GetTransientPackage();
	FString ObjectName = TEXT("NoolithMesh_") + DebugName;
	for (TCHAR& Ch : ObjectName)
	{
		if (!FChar::IsAlnum(Ch) && Ch != TEXT('_'))
		{
			Ch = TEXT('_');
		}
	}
	UStaticMesh* StaticMesh = NewObject<UStaticMesh>(OuterObject,
		MakeUniqueObjectName(OuterObject, UStaticMesh::StaticClass(), FName(*ObjectName)), RF_Transient);

	for (int32 SectionIndex = 0; SectionIndex < Mesh.Sections.Num(); ++SectionIndex)
	{
		const uint32 MaterialIndex = Mesh.Sections[SectionIndex].MaterialIndex;
		UMaterialInterface* Material = Materials.IsValidIndex(static_cast<int32>(MaterialIndex)) ? Materials[MaterialIndex] : nullptr;
		StaticMesh->GetStaticMaterials().Add(FStaticMaterial(Material, SlotName(SectionIndex), SlotName(SectionIndex)));
	}

	UStaticMesh::FBuildMeshDescriptionsParams Params;
	Params.bBuildSimpleCollision = false;
	Params.bFastBuild = true;
	Params.bAllowCpuAccess = false;

	TArray<const FMeshDescription*> Descriptions;
	Descriptions.Add(&Description);
	const FNoolithLoadTimer Timer(TEXT("mesh: build - BuildFromMeshDescriptions"));
	if (!StaticMesh->BuildFromMeshDescriptions(Descriptions, Params))
	{
		OutError = TEXT("BuildFromMeshDescriptions failed");
		return nullptr;
	}
	return StaticMesh;
}
