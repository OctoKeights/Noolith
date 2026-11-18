#include "NoolithSurfaces.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"

#include "NoolithText.h"

#include "Engine/World.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace
{
	constexpr float CellSize = 10000.0f; // the converter's 100 m level cells
	constexpr float Bucket = 200.0f;     // 2 m lookup grid inside a cell

	/** A pair's list of names, gathered. */
	void AddSurfacePairText(void* User, NoolithStr Text)
	{
		static_cast<TArray<FString>*>(User)->Add(NoolithToString(Text));
	}
}

int32 NoolithRemovePassableTriangles(FNoolithMeshData& Collision, const NoolithMaterials* Materials)
{
	if (!Materials)
	{
		return 0;
	}
	TArray<uint32> Kept;
	Kept.Reserve(Collision.Indices.Num());
	TArray<FNoolithMeshSection> Sections;
	int32 Removed = 0;
	for (const FNoolithMeshSection& Section : Collision.Sections)
	{
		bool bPassable = false;
		if (Collision.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)))
		{
			const FString& Shader = Collision.Materials[Section.MaterialIndex].Shader;
			if (Shader.StartsWith(TEXT("gamemtl:")))
			{
				// level.cform stores the material's id (CLevel::Load_GameSpecific_CFORM turns it into an index).
				const int32 Index = noolith_materials_index_of_id(Materials, static_cast<uint32_t>(FCString::Atoi(*Shader.Mid(8))));
				NoolithMaterial Material;
				bPassable = Index >= 0 && noolith_materials_get(Materials, static_cast<size_t>(Index), &Material) &&
					(Material.flags & NOOLITH_MATERIAL_PASSABLE) != 0;
			}
		}
		const uint32 End = FMath::Min<uint32>(Section.FirstIndex + Section.IndexCount, static_cast<uint32>(Collision.Indices.Num()));
		if (bPassable)
		{
			Removed += static_cast<int32>((End - Section.FirstIndex) / 3);
			continue;
		}
		FNoolithMeshSection Out = Section;
		Out.FirstIndex = static_cast<uint32>(Kept.Num());
		for (uint32 I = Section.FirstIndex; I < End; ++I)
		{
			Kept.Add(Collision.Indices[I]);
		}
		Out.IndexCount = static_cast<uint32>(Kept.Num()) - Out.FirstIndex;
		Sections.Add(Out);
	}
	Collision.Indices = MoveTemp(Kept);
	Collision.Sections = MoveTemp(Sections);
	return Removed;
}

FNoolithMaterialsPtr NoolithLoadGameMaterials(const FString& GameDataDir)
{
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(GameDataDir, TEXT("gamemtl.xr"))))
	{
		return FNoolithMaterialsPtr(nullptr, &noolith_materials_free);
	}
	return FNoolithMaterialsPtr(
		noolith_materials_load(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}),
		&noolith_materials_free);
}

UNoolithSurfaceSubsystem* UNoolithSurfaceSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithSurfaceSubsystem>() : nullptr;
}

void UNoolithSurfaceSubsystem::Deinitialize()
{
	ClearLevel();
	Materials.reset();
	MaterialList.Reset();
	Super::Deinitialize();
}

const NoolithMaterials* UNoolithSurfaceSubsystem::GetMaterials()
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(GetWorld());
	if (!Assets)
	{
		return nullptr;
	}
	const FString File = FPaths::Combine(Assets->GetGameDataDir(), TEXT("gamemtl.xr"));
	if (File == MaterialsFile)
	{
		return Materials.get();
	}
	MaterialsFile = File;
	Materials.reset();
	MaterialList.Reset();
	DefaultMaterial = INDEX_NONE;
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s not found; no surface materials (footsteps use one sound)."), *File);
		return nullptr;
	}
	Materials.reset(noolith_materials_load(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}));
	if (!Materials)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: gamemtl.xr: %s"), *NoolithToString(noolith_last_error()));
		return nullptr;
	}
	// Read out once: the lookups below run for every triangle they test.
	const size_t Count = noolith_materials_count(Materials.get());
	MaterialList.Reserve(static_cast<int32>(Count));
	for (size_t Index = 0; Index < Count; ++Index)
	{
		FNoolithGameMaterial& Material = MaterialList.AddDefaulted_GetRef();
		if (noolith_materials_get(Materials.get(), Index, &Material.Info))
		{
			Material.Name = NoolithToString(Material.Info.name);
		}
		Material.Info.name = NoolithStr{};
	}
	DefaultMaterial = noolith_materials_index_of(Materials.get(), noolith_str("default"));
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d game materials, %d material pairs"),
		MaterialList.Num(), static_cast<int32>(noolith_materials_pair_count(Materials.get())));
	return Materials.get();
}

void UNoolithSurfaceSubsystem::SetLevel(const FString& InLevelDir)
{
	ClearLevel();
	LevelDir = InLevelDir;
	GetMaterials();
}

void UNoolithSurfaceSubsystem::ClearLevel()
{
	Cells.Reset();
	LevelDir.Reset();
	bHasMaterials = false;
}

UNoolithSurfaceSubsystem::FCell* UNoolithSurfaceSubsystem::GetCell(int32 X, int32 Y)
{
	if (LevelDir.IsEmpty())
	{
		return nullptr;
	}
	const FIntPoint Key(X, Y);
	if (TUniquePtr<FCell>* Found = Cells.Find(Key))
	{
		return Found->Get();
	}
	FCell& Cell = *Cells.Add(Key, MakeUnique<FCell>());
	Cell.bLoaded = true;

	const FString File = FPaths::Combine(LevelDir, FString::Printf(TEXT("collision_%d_%d.nmesh"), X, Y));
	if (!IFileManager::Get().FileExists(*File))
	{
		return &Cell; // nothing in this cell
	}
	FNoolithMeshData Data;
	FString Error;
	if (!Data.LoadFromFile(File, Error))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s: %s"), *File, *Error);
		return &Cell;
	}
	Cell.Positions = MoveTemp(Data.Positions);
	Cell.Indices = MoveTemp(Data.Indices);
	Cell.Materials.Init(static_cast<int16>(DefaultMaterial), Cell.Indices.Num() / 3);
	for (const FNoolithMeshSection& Section : Data.Sections)
	{
		int32 Material = DefaultMaterial;
		if (Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)))
		{
			const FString& Shader = Data.Materials[Section.MaterialIndex].Shader;
			if (Shader.StartsWith(TEXT("gamemtl:")))
			{
				// The material's id (CLevel::Load_GameSpecific_CFORM: ids are translated to indices on load).
				const int32 Index = Materials ? noolith_materials_index_of_id(Materials.get(), static_cast<uint32_t>(FCString::Atoi(*Shader.Mid(8)))) : INDEX_NONE;
				Material = Index >= 0 ? Index : DefaultMaterial;
				bHasMaterials = true;
			}
		}
		const int32 FirstTri = static_cast<int32>(Section.FirstIndex / 3);
		const int32 Count = static_cast<int32>(Section.IndexCount / 3);
		for (int32 T = FirstTri; T < FirstTri + Count && T < Cell.Materials.Num(); ++T)
		{
			Cell.Materials[T] = static_cast<int16>(Material);
		}
	}

	// Bucket the triangles by their 2D bounds.
	FBox2f Bounds(ForceInit);
	for (const FVector3f& P : Cell.Positions)
	{
		Bounds += FVector2f(P.X, P.Y);
	}
	if (!Bounds.bIsValid)
	{
		return &Cell;
	}
	Cell.Min = Bounds.Min;
	Cell.SizeX = FMath::Max(1, FMath::CeilToInt((Bounds.Max.X - Bounds.Min.X) / Bucket) + 1);
	Cell.SizeY = FMath::Max(1, FMath::CeilToInt((Bounds.Max.Y - Bounds.Min.Y) / Bucket) + 1);
	Cell.Grid.SetNum(Cell.SizeX * Cell.SizeY);
	const int32 TriCount = Cell.Indices.Num() / 3;
	for (int32 T = 0; T < TriCount; ++T)
	{
		const FVector3f& A = Cell.Positions[Cell.Indices[T * 3]];
		const FVector3f& B = Cell.Positions[Cell.Indices[T * 3 + 1]];
		const FVector3f& C = Cell.Positions[Cell.Indices[T * 3 + 2]];
		const int32 X0 = FMath::FloorToInt((FMath::Min3(A.X, B.X, C.X) - Cell.Min.X) / Bucket);
		const int32 X1 = FMath::FloorToInt((FMath::Max3(A.X, B.X, C.X) - Cell.Min.X) / Bucket);
		const int32 Y0 = FMath::FloorToInt((FMath::Min3(A.Y, B.Y, C.Y) - Cell.Min.Y) / Bucket);
		const int32 Y1 = FMath::FloorToInt((FMath::Max3(A.Y, B.Y, C.Y) - Cell.Min.Y) / Bucket);
		for (int32 GY = FMath::Max(0, Y0); GY <= Y1 && GY < Cell.SizeY; ++GY)
		{
			for (int32 GX = FMath::Max(0, X0); GX <= X1 && GX < Cell.SizeX; ++GX)
			{
				Cell.Grid[GY * Cell.SizeX + GX].Add(T);
			}
		}
	}
	return &Cell;
}

bool UNoolithSurfaceSubsystem::QueryCell(FCell& Cell, const FVector& Point, float Top, float Bottom, ENoolithSurfaceSkip Skip, FNoolithSurfaceHit& Out)
{
	if (Cell.Grid.Num() == 0)
	{
		return false;
	}
	const int32 GX = FMath::FloorToInt((Point.X - Cell.Min.X) / Bucket);
	const int32 GY = FMath::FloorToInt((Point.Y - Cell.Min.Y) / Bucket);
	if (GX < 0 || GY < 0 || GX >= Cell.SizeX || GY >= Cell.SizeY)
	{
		return false;
	}
	bool bFound = false;
	const float PX = static_cast<float>(Point.X), PY = static_cast<float>(Point.Y);
	for (const int32 T : Cell.Grid[GY * Cell.SizeX + GX])
	{
		const FVector3f& A = Cell.Positions[Cell.Indices[T * 3]];
		const FVector3f& B = Cell.Positions[Cell.Indices[T * 3 + 1]];
		const FVector3f& C = Cell.Positions[Cell.Indices[T * 3 + 2]];
		const float D = (B.Y - C.Y) * (A.X - C.X) + (C.X - B.X) * (A.Y - C.Y);
		if (FMath::Abs(D) < 1.0f)
		{
			continue; // vertical (a wall) or degenerate
		}
		const float U = ((B.Y - C.Y) * (PX - C.X) + (C.X - B.X) * (PY - C.Y)) / D;
		const float V = ((C.Y - A.Y) * (PX - C.X) + (A.X - C.X) * (PY - C.Y)) / D;
		const float W = 1.0f - U - V;
		if (U < -1e-4f || V < -1e-4f || W < -1e-4f)
		{
			continue;
		}
		const float Z = U * A.Z + V * B.Z + W * C.Z;
		if (Z > Top || Z < Bottom || (bFound && Z <= Out.GroundZ))
		{
			continue;
		}
		const int32 Material = Cell.Materials.IsValidIndex(T) ? Cell.Materials[T] : DefaultMaterial;
		const FNoolithGameMaterial* M = MaterialList.IsValidIndex(Material) ? &MaterialList[Material] : nullptr;
		const bool bPassable = M && (M->Info.flags & NOOLITH_MATERIAL_PASSABLE) != 0;
		if ((Skip == ENoolithSurfaceSkip::Passable && bPassable) ||
			(Skip == ENoolithSurfaceSkip::ActorObstacle && M && (M->Info.flags & NOOLITH_MATERIAL_ACTOR_OBSTACLE) != 0))
		{
			continue;
		}
		bFound = true;
		Out.GroundZ = Z;
		Out.MaterialIndex = Material;
		Out.bPassable = bPassable;
		Out.bLiquid = M && (M->Info.flags & NOOLITH_MATERIAL_LIQUID) != 0;
		Out.MaterialName = M ? M->Name : FString();
	}
	return bFound;
}

const FNoolithGameMaterial* UNoolithSurfaceSubsystem::GetMaterial(int32 Index)
{
	GetMaterials();
	return MaterialList.IsValidIndex(Index) ? &MaterialList[Index] : nullptr;
}

int32 UNoolithSurfaceSubsystem::FindMaterial(const FString& Name)
{
	const NoolithMaterials* Library = GetMaterials();
	if (!Library)
	{
		return INDEX_NONE;
	}
	const FNoolithUtf8 Text(Name);
	const int32 Index = noolith_materials_index_of(Library, Text.Str());
	return Index >= 0 ? Index : INDEX_NONE;
}

bool UNoolithSurfaceSubsystem::GetPairList(int32 Index0, int32 Index1, int32 Kind, TArray<FString>& Out)
{
	Out.Reset();
	const NoolithMaterials* Library = GetMaterials();
	if (!Library || Index0 < 0 || Index1 < 0)
	{
		return false;
	}
	return noolith_materials_pair_list(Library, Index0, Index1, Kind, &AddSurfacePairText, &Out) >= 0;
}

bool UNoolithSurfaceSubsystem::FindMaterialAt(const FVector& Point, FNoolithSurfaceHit& Out, float Tolerance)
{
	const int32 CX = FMath::FloorToInt(static_cast<float>(Point.X) / CellSize);
	const int32 CY = FMath::FloorToInt(static_cast<float>(Point.Y) / CellSize);
	const FVector3f P(Point);
	float BestDistance = Tolerance;
	bool bFound = false;
	for (int32 DY = -1; DY <= 1; ++DY)
	{
		for (int32 DX = -1; DX <= 1; ++DX)
		{
			FCell* Cell = GetCell(CX + DX, CY + DY);
			if (!Cell || Cell->Grid.Num() == 0)
			{
				continue;
			}
			const int32 GX = FMath::FloorToInt((P.X - Cell->Min.X) / Bucket);
			const int32 GY = FMath::FloorToInt((P.Y - Cell->Min.Y) / Bucket);
			if (GX < 0 || GY < 0 || GX >= Cell->SizeX || GY >= Cell->SizeY)
			{
				continue;
			}
			for (const int32 T : Cell->Grid[GY * Cell->SizeX + GX])
			{
				const FVector3f& A = Cell->Positions[Cell->Indices[T * 3]];
				const FVector3f& B = Cell->Positions[Cell->Indices[T * 3 + 1]];
				const FVector3f& C = Cell->Positions[Cell->Indices[T * 3 + 2]];
				FVector3f N = FVector3f::CrossProduct(B - A, C - A);
				const float Area = N.Size();
				if (Area < 1e-3f)
				{
					continue;
				}
				N /= Area;
				const float Dist = FMath::Abs(FVector3f::DotProduct(P - A, N));
				if (Dist > BestDistance)
				{
					continue;
				}
				// The point on the plane inside the triangle (barycentric, with a little slack).
				const FVector3f Q = P - N * FVector3f::DotProduct(P - A, N);
				const float W0 = FVector3f::DotProduct(FVector3f::CrossProduct(B - A, Q - A), N);
				const float W1 = FVector3f::DotProduct(FVector3f::CrossProduct(C - B, Q - B), N);
				const float W2 = FVector3f::DotProduct(FVector3f::CrossProduct(A - C, Q - C), N);
				const float Slack = -Area * 0.01f;
				if (W0 < Slack || W1 < Slack || W2 < Slack)
				{
					continue;
				}
				const int32 Material = Cell->Materials.IsValidIndex(T) ? Cell->Materials[T] : DefaultMaterial;
				const FNoolithGameMaterial* M = GetMaterial(Material);
				BestDistance = Dist;
				bFound = true;
				Out.GroundZ = Q.Z;
				Out.MaterialIndex = Material;
				Out.bPassable = M && (M->Info.flags & NOOLITH_MATERIAL_PASSABLE) != 0;
				Out.bLiquid = M && (M->Info.flags & NOOLITH_MATERIAL_LIQUID) != 0;
				Out.MaterialName = M ? M->Name : FString();
			}
		}
	}
	return bFound;
}

bool UNoolithSurfaceSubsystem::FindSurface(const FVector& Point, float Up, float Down, FNoolithSurfaceHit& Out, ENoolithSurfaceSkip Skip)
{
	const int32 CX = FMath::FloorToInt(static_cast<float>(Point.X) / CellSize);
	const int32 CY = FMath::FloorToInt(static_cast<float>(Point.Y) / CellSize);
	const float Top = static_cast<float>(Point.Z) + Up;
	const float Bottom = static_cast<float>(Point.Z) - Down;

	// Triangles belong to the cell holding their centre, so big ones near an edge sit in the
	// neighbouring cell: look there too, keeping the highest surface.
	bool bFound = false;
	FNoolithSurfaceHit Best;
	for (int32 DY = -1; DY <= 1; ++DY)
	{
		for (int32 DX = -1; DX <= 1; ++DX)
		{
			const float PX = static_cast<float>(Point.X), PY = static_cast<float>(Point.Y);
			const float EdgeX = DX < 0 ? PX - CX * CellSize : DX > 0 ? (CX + 1) * CellSize - PX : 0.0f;
			const float EdgeY = DY < 0 ? PY - CY * CellSize : DY > 0 ? (CY + 1) * CellSize - PY : 0.0f;
			if (EdgeX > 3000.0f || EdgeY > 3000.0f)
			{
				continue; // more than 30 m from that neighbour
			}
			FCell* Cell = GetCell(CX + DX, CY + DY);
			FNoolithSurfaceHit Hit;
			if (Cell && QueryCell(*Cell, Point, Top, Bottom, Skip, Hit) && (!bFound || Hit.GroundZ > Best.GroundZ))
			{
				Best = Hit;
				bFound = true;
			}
		}
	}
	if (bFound)
	{
		Out = Best;
	}
	return bFound;
}

int32 UNoolithSurfaceSubsystem::GatherTriangles(float MinX, float MinY, float MaxX, float MaxY, float Bottom, float Top, TArray<FVector4f>& Out,
	bool bSkipPassable)
{
	// As FindSurface: triangles sit in the cell holding their centre, so look up to 30 m into the neighbours.
	const int32 CX0 = FMath::FloorToInt((MinX - 3000.0f) / CellSize), CX1 = FMath::FloorToInt((MaxX + 3000.0f) / CellSize);
	const int32 CY0 = FMath::FloorToInt((MinY - 3000.0f) / CellSize), CY1 = FMath::FloorToInt((MaxY + 3000.0f) / CellSize);
	int32 Added = 0;
	TSet<int32> Seen;
	for (int32 CY = CY0; CY <= CY1; ++CY)
	{
		for (int32 CX = CX0; CX <= CX1; ++CX)
		{
			FCell* Cell = GetCell(CX, CY);
			if (!Cell || Cell->Grid.Num() == 0)
			{
				continue;
			}
			const int32 GX0 = FMath::Max(0, FMath::FloorToInt((MinX - Cell->Min.X) / Bucket));
			const int32 GX1 = FMath::Min(Cell->SizeX - 1, FMath::FloorToInt((MaxX - Cell->Min.X) / Bucket));
			const int32 GY0 = FMath::Max(0, FMath::FloorToInt((MinY - Cell->Min.Y) / Bucket));
			const int32 GY1 = FMath::Min(Cell->SizeY - 1, FMath::FloorToInt((MaxY - Cell->Min.Y) / Bucket));
			Seen.Reset();
			for (int32 GY = GY0; GY <= GY1; ++GY)
			{
				for (int32 GX = GX0; GX <= GX1; ++GX)
				{
					for (const int32 T : Cell->Grid[GY * Cell->SizeX + GX])
					{
						bool bAlready = false;
						Seen.Add(T, &bAlready);
						if (bAlready)
						{
							continue;
						}
						const FVector3f& A = Cell->Positions[Cell->Indices[T * 3]];
						const FVector3f& B = Cell->Positions[Cell->Indices[T * 3 + 1]];
						const FVector3f& C = Cell->Positions[Cell->Indices[T * 3 + 2]];
						if (FMath::Max3(A.Z, B.Z, C.Z) < Bottom || FMath::Min3(A.Z, B.Z, C.Z) > Top ||
							FMath::Max3(A.X, B.X, C.X) < MinX || FMath::Min3(A.X, B.X, C.X) > MaxX ||
							FMath::Max3(A.Y, B.Y, C.Y) < MinY || FMath::Min3(A.Y, B.Y, C.Y) > MaxY)
						{
							continue;
						}
						const int32 Material = Cell->Materials.IsValidIndex(T) ? Cell->Materials[T] : DefaultMaterial;
						const FNoolithGameMaterial* M = MaterialList.IsValidIndex(Material) ? &MaterialList[Material] : nullptr;
						if (bSkipPassable && M && (M->Info.flags & NOOLITH_MATERIAL_PASSABLE) != 0)
						{
							continue;
						}
						const float Liquid = M && (M->Info.flags & NOOLITH_MATERIAL_LIQUID) != 0 ? 1.0f : 0.0f;
						Out.Add(FVector4f(A.Y * 0.01f, A.Z * 0.01f, A.X * 0.01f, Liquid));
						Out.Add(FVector4f(B.Y * 0.01f, B.Z * 0.01f, B.X * 0.01f, 0.0f));
						Out.Add(FVector4f(C.Y * 0.01f, C.Z * 0.01f, C.X * 0.01f, 0.0f));
						++Added;
					}
				}
			}
		}
	}
	return Added;
}
