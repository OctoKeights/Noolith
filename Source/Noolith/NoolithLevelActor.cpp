#include "NoolithLevelActor.h"
#include "NoolithLog.h"
#include "NoolithAnomalies.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithCombat.h"
#include "NoolithItems.h"
#include "NoolithMeshLoader.h"
#include "NoolithProgress.h"
#include "NoolithImportedAssets.h"
#include "NoolithMeshInfo.h"
#include "NoolithLamp.h"
#include "NoolithLoadingScreen.h"
#include "NoolithSound.h"
#include "NoolithSurfaces.h"
#include "NoolithGrass.h"
#include "NoolithParticles.h"
#include "NoolithSkeletal.h"
#include "NoolithPopulation.h"
#include "NoolithScripting.h"
#include "NoolithPhysics.h"
#include "NoolithServerEntities.h"
#include "NoolithText.h"

#include "noolith.h"

#include <memory>

#include "Components/BoxComponent.h"
#include "Components/ModelComponent.h"
#include "Engine/Level.h"
#include "GameFramework/Volume.h"
#include "Components/BrushComponent.h"
#include "Engine/Brush.h"
#include "Components/SkyAtmosphereComponent.h"
#include "Engine/Light.h"
#include "Camera/PlayerCameraManager.h"
#include "GameFramework/PlayerStart.h"
#include "GameFramework/HUD.h"
#include "GameFramework/Pawn.h"
#include "GameFramework/Controller.h"
#include "GameFramework/Info.h"
#include "EngineUtils.h"
#include "Engine/StaticMeshActor.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "HAL/FileManager.h"

#include "Components/HierarchicalInstancedStaticMeshComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/CollisionProfile.h"
#include "Engine/World.h"
#include "Engine/StaticMesh.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "PhysicsEngine/BodySetup.h"
#include "ProceduralMeshComponent.h"
#include "Async/Async.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

static TAutoConsoleVariable<int32> CVarNoolithLevelLights(
	TEXT("noolith.LevelLights"),
	1,
	TEXT("Place the level's lamps as Unreal lights (ANoolithLamp) with the game's colour, range and falloff (0 = no lamps). ")
	TEXT("The game's sun is never used: Unreal's sun and sky light the level. Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelCollision(
	TEXT("noolith.LevelCollision"),
	1,
	TEXT("Build collision from level.cform (0 = off, 1 = on). Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelPeople(
	TEXT("noolith.LevelPeople"),
	1,
	TEXT("Place the level's people and monsters (0 = none). With the game's A-Life simulation running (noolith.ALife) they come ")
	TEXT("from it around the player; else where the game starts them (Call of Pripyat's simulation start positions, the creatures ")
	TEXT("in Shadow of Chernobyl's and Clear Sky's all.spawn), standing in their idle. Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelProps(
	TEXT("noolith.LevelProps"),
	1,
	TEXT("Place the level's props from level.spawn: boxes, barrels, furniture, items, doors, lamps (0 = off). Applies to levels loaded afterwards."));

static TAutoConsoleVariable<float> CVarNoolithWaterDetail(
	TEXT("noolith.WaterDetail"),
	100.0f,
	TEXT("Spacing (cm) of the grid the level's water is rebuilt as, so it can move with the waves (smaller = smoother waves, more triangles). ")
	TEXT("Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelNanite(
	TEXT("noolith.LevelNanite"),
	0,
	TEXT("1: use level meshes imported in the editor with noolith.ImportNanite when they exist. 0 (default): build the level's meshes at runtime, ")
	TEXT("as packaged builds do (the games' levels don't need Nanite). ")
	TEXT("Applies to levels loaded afterwards."));

ANoolithLevelActor::ANoolithLevelActor()
{
	PrimaryActorTick.bCanEverTick = false;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	Root->SetMobility(EComponentMobility::Static);
	SetRootComponent(Root);
}

namespace
{
	FVector ReadVector(const TArray<TSharedPtr<FJsonValue>>& Values)
	{
		return Values.Num() >= 3 ? FVector(Values[0]->AsNumber(), Values[1]->AsNumber(), Values[2]->AsNumber()) : FVector::ZeroVector;
	}
}

/**
 * Reads a level's cell meshes and fills their mesh descriptions on worker threads, a few cells
 * ahead of the game thread, which turns each into a static mesh (BuildFromMeshDescriptions has to
 * run there). Only so many cells ahead are held at once, so a large level isn't all in memory twice.
 */
class FNoolithCellMeshPreparer
{
public:
	explicit FNoolithCellMeshPreparer(TArray<FString> InPaths)
		: Paths(MoveTemp(InPaths)), Ahead(FMath::Max(4, 2 * FPlatformMisc::NumberOfWorkerThreadsToSpawn()))
	{
		Futures.SetNum(Paths.Num());
		LaunchThrough(Ahead - 1);
	}

	/** Cell Index's prepared mesh, waiting for it if it isn't ready yet; starts the ones after it. */
	TSharedPtr<FNoolithPreparedMesh> Take(int32 Index)
	{
		LaunchThrough(Index + Ahead);
		if (!Futures.IsValidIndex(Index) || !Futures[Index].IsValid())
		{
			return nullptr;
		}
		TSharedPtr<FNoolithPreparedMesh> Result;
		{
			const FNoolithLoadTimer Timer(TEXT("geometry: waiting for worker threads"));
			Result = Futures[Index].Get();
		}
		Futures[Index] = TFuture<TSharedPtr<FNoolithPreparedMesh>>();
		return Result;
	}

private:
	void LaunchThrough(int32 Last)
	{
		Last = FMath::Min(Last, Paths.Num() - 1);
		for (; Launched <= Last; ++Launched)
		{
			Futures[Launched] = Async(EAsyncExecution::ThreadPool, [Path = Paths[Launched]]()
			{
				TSharedPtr<FNoolithPreparedMesh> Mesh = MakeShared<FNoolithPreparedMesh>();
				if (!FNoolithMeshLoader::PrepareMesh(Path, *Mesh) && Mesh->Error.IsEmpty())
				{
					Mesh->Error = TEXT("cannot prepare ") + Path;
				}
				return Mesh;
			});
		}
	}

	TArray<FString> Paths;
	TArray<TFuture<TSharedPtr<FNoolithPreparedMesh>>> Futures;
	int32 Launched = 0;
	int32 Ahead = 4;
};

bool ANoolithLevelActor::BuildLevel(const FString& InLevelName, FString& OutError, TFunction<void(ANoolithLevelActor&)> OnBuilt)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Assets)
	{
		OutError = TEXT("no Noolith asset subsystem (is a game running?)");
		return false;
	}
	if (bBuilding)
	{
		OutError = TEXT("this level actor is already building");
		return false;
	}

	LevelName = InLevelName.ToLower();
	LevelDir = FPaths::Combine(Assets->GetGameDataDir(), TEXT("levels"), LevelName);
	FString JsonText;
	if (!FFileHelper::LoadFileToString(JsonText, *FPaths::Combine(LevelDir, TEXT("level.json"))))
	{
		OutError = FString::Printf(TEXT("%s/level.json not found; convert the game first (noolith.Convert)"), *LevelDir);
		return false;
	}
	TSharedPtr<FJsonObject> Json;
	if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(JsonText), Json) || !Json.IsValid())
	{
		OutError = TEXT("level.json is not valid JSON");
		return false;
	}

	// What the props need, read on a worker thread while the level is built (the first time a
	// game's level loads): system.ltx with the characters (anomalies, items) and physics.json (loose
	// objects). Both are cached behind a lock, so a prop that needs one first just waits for it.
	Async(EAsyncExecution::ThreadPool, [DataDir = Assets->GetGameDataDir()]()
	{
		const FNoolithLoadTimer Timer(TEXT("system.ltx and physics.json (worker thread)"));
		FNoolithGameConfig::Get(DataDir);
		FNoolithPhysicsLibrary::Get(DataDir);
	});

	// One work item per cell, tree type and collision cell; RunOnGameThread spreads them over
	// frames so the screen keeps updating. Collision first: it cooks on worker threads while the
	// geometry is built, and is waited for before the props (loose objects fall onto it).
	TArray<FNoolithWorkItem> Work;
	const bool bCollision = CVarNoolithLevelCollision.GetValueOnGameThread() != 0;
	if (bCollision)
	{
		for (const TSharedPtr<FJsonValue>& Value : Json->GetArrayField(TEXT("collision")))
		{
			const FString File = Value->AsString();
			Work.Add({TEXT("collision"), [this, File]() { AddCollision(File); }});
		}
	}
	// The cells' meshes are read and their mesh descriptions filled on worker threads, ahead of
	// the game thread (not for Nanite levels, whose cells are imported assets).
	const TArray<TSharedPtr<FJsonValue>>& CellValues = Json->GetArrayField(TEXT("cells"));
	TSharedPtr<FNoolithCellMeshPreparer> Preparer;
	if (CVarNoolithLevelNanite.GetValueOnGameThread() == 0)
	{
		TArray<FString> CellPaths;
		for (const TSharedPtr<FJsonValue>& Value : CellValues)
		{
			FString File = Value->AsObject()->GetStringField(TEXT("mesh"));
			if (!File.EndsWith(TEXT(".nmesh")))
			{
				File += TEXT(".nmesh");
			}
			CellPaths.Add(FPaths::Combine(LevelDir, File));
		}
		Preparer = MakeShared<FNoolithCellMeshPreparer>(MoveTemp(CellPaths));
	}
	for (int32 CellIndex = 0; CellIndex < CellValues.Num(); ++CellIndex)
	{
		const TSharedPtr<FJsonObject> Cell = CellValues[CellIndex]->AsObject();
		Work.Add({TEXT("geometry"), [this, Cell, Preparer, CellIndex]()
		{
			const TSharedPtr<FNoolithPreparedMesh> Prepared = Preparer ? Preparer->Take(CellIndex) : nullptr;
			AddCell(Cell, Prepared.Get());
		}});
	}
	for (const TSharedPtr<FJsonValue>& Value : Json->GetArrayField(TEXT("trees")))
	{
		const TSharedPtr<FJsonObject> Tree = Value->AsObject();
		Work.Add({TEXT("trees"), [this, Tree]() { AddTree(Tree); }});
	}
	if (bCollision)
	{
		// Every cell's collision cooked before going on (or, if one never finishes, 30 s at most).
		FNoolithWorkItem Cooked;
		Cooked.Stage = TEXT("collision cooking");
		Cooked.Wait = [this, Start = -1.0]() mutable
		{
			const double Now = FPlatformTime::Seconds();
			Start = Start < 0.0 ? Now : Start;
			if (IsCollisionCooked())
			{
				FNoolithLoadTimes::Add(TEXT("collision cooking: waited for at the end"), Now - Start);
				return true;
			}
			if (Now - Start > 30.0)
			{
				UE_LOG(LogNoolith, Warning, TEXT("Level %s: some collision still cooking after 30 s; going on without waiting."), *LevelName);
				return true;
			}
			return false;
		};
		Work.Add(MoveTemp(Cooked));
	}
	if (CVarNoolithLevelLights.GetValueOnGameThread() != 0)
	{
		const TArray<TSharedPtr<FJsonValue>> LightValues = Json->GetArrayField(TEXT("lights"));
		Work.Add({TEXT("lights"), [this, LightValues]() { AddLights(LightValues); }});
	}

	// Surface materials (footsteps, grass placement) come from the collision cells, read on demand.
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld()))
	{
		Surfaces->SetLevel(LevelDir);
	}
	// level.spawn: the player start, and the props (one work item per model).
	TArray<FPropGroup> PropGroups = ReadSpawn();
	if (CVarNoolithLevelProps.GetValueOnGameThread() != 0)
	{
		for (FPropGroup& Group : PropGroups)
		{
			Work.Add({TEXT("props"), [this, Group = MoveTemp(Group)]() { const FNoolithLoadTimer Timer(TEXT("props: placed models")); AddProps(Group); }});
		}
		for (FPhysicSpawn& Spawn : PhysicSpawns)
		{
			Work.Add({TEXT("props"), [this, Spawn = MoveTemp(Spawn)]() { const FNoolithLoadTimer Timer(TEXT("props: loose physics objects")); AddPhysicObject(Spawn); }});
		}
	}
	PhysicSpawns.Reset();
	// The items lying about (the ones not taken before), with the props.
	Work.Add({TEXT("props"), [this, Items = MoveTemp(LevelItems)]()
	{
		const FNoolithLoadTimer Timer(TEXT("props: items lying about"));
		if (UNoolithItemSubsystem* ItemSubsystem = UNoolithItemSubsystem::Get(GetWorld()))
		{
			ItemSubsystem->AddLevelItems(LevelName, Items);
		}
	}});
	LevelItems.Reset();
	// The anomalies, with them.
	Work.Add({TEXT("props"), [this, Zones = MoveTemp(LevelZones)]()
	{
		const FNoolithLoadTimer Timer(TEXT("props: anomalies"));
		if (UNoolithAnomalySubsystem* Anomalies = UNoolithAnomalySubsystem::Get(GetWorld()))
		{
			Anomalies->AddLevelZones(Zones);
		}
	}});
	LevelZones.Reset();
	Work.Add({TEXT("grass"), [this]() { AddGrass(); }});
	Work.Add({TEXT("particles"), [this]() { AddParticles(); }});
	// People and monsters, last: they stand on the level's surfaces. With the game's A-Life
	// simulation running they come from it instead, around the player (UNoolithScriptSubsystem).
	bPeopleFromALife = CVarNoolithLevelPeople.GetValueOnGameThread() != 0 && UNoolithScriptSubsystem::WillRunALife(Assets->GetGameDataDir());
	if (CVarNoolithLevelPeople.GetValueOnGameThread() != 0 && !bPeopleFromALife)
	{
		for (FNoolithPlacement& Placement : NoolithLevelPopulation(Assets->GetGameDataDir(), LevelName))
		{
			Work.Add({TEXT("people"), [this, Placement = MoveTemp(Placement)]() { AddPerson(Placement); }});
		}
	}

	// What the level's steps cache (its cell meshes, lightmaps, terrain textures, materials, props)
	// is the level's: released from the caches again when it goes (EndPlay).
	for (FNoolithWorkItem& Item : Work)
	{
		if (!Item.Run)
		{
			continue; // only waits
		}
		Item.Run = [this, Step = MoveTemp(Item.Run)]()
		{
			UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
			if (Assets)
			{
				Assets->BeginLevelLoads(LevelName);
			}
			Step();
			if (Assets)
			{
				Assets->EndLevelLoads();
			}
		};
	}

	RemoveMapGround();
	bBuilding = true;
	// Behind the loading screen the frames aren't needed for anything else: more work in each (the
	// screen still updates about ten times a second). Watching the level being built: 15 ms.
	const UNoolithLoadingScreenSubsystem* LoadingScreen = GetWorld() ? GetWorld()->GetSubsystem<UNoolithLoadingScreenSubsystem>() : nullptr;
	const double BudgetMs = LoadingScreen && LoadingScreen->ShouldShow() ? 100.0 : 15.0;
	FNoolithProgress::RunOnGameThread(TEXT("Loading ") + LevelName, MoveTemp(Work), [this, OnBuilt]() -> FString
	{
		bBuilding = false;
		const FString Summary = FString::Printf(
			TEXT("%d cells (%d triangles), %d tree types (%d instances), %d collision triangles, %d lights, %d props, %d people, %d particle effects, %d failed, %d meshes from noolith.ImportNanite%s"),
			CellComponents.Num(), Triangles, TreeComponents.Num(), TreeInstances, CollisionTriangles, Lights, Props, People, Particles.Num(), Failed, ImportedMeshes,
			bHasPlayerStart ? TEXT(", player start from level.spawn") : TEXT(""));
		if (CellComponents.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Level %s has no geometry."), *LevelName);
		}
		if (UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(GetWorld()))
		{
			const FNoolithLoadTimer SoundTimer(TEXT("end: level sounds (snd_env, snd_static)"));
			Sound->LoadLevelSounds(LevelDir); // level.snd_static
		}
		if (OnBuilt)
		{
			OnBuilt(*this);
		}
		return Summary;
	}, this, BudgetMs);
	return true;
}

UStaticMesh* ANoolithLevelActor::LoadImportedMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials)
{
	OutSectionMaterials.Reset();
	if (CVarNoolithLevelNanite.GetValueOnGameThread() == 0)
	{
		return nullptr;
	}
	FString Game;
	if (IConsoleVariable* GameVar = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game")))
	{
		Game = GameVar->GetString();
	}
	const FString Package = NoolithImportedAssets::LevelMeshPackage(Game, LevelName, File);
	if (!FPackageName::DoesPackageExist(Package))
	{
		return nullptr;
	}
	UStaticMesh* Mesh = LoadObject<UStaticMesh>(nullptr, *NoolithImportedAssets::ObjectPath(Package));
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Mesh || !Assets)
	{
		return nullptr;
	}

	// Materials are made at runtime, as for runtime-built meshes, from the X-Ray materials the
	// import stored on the asset.
	if (const UNoolithMeshInfo* Info = Mesh->GetAssetUserData<UNoolithMeshInfo>())
	{
		for (const FNoolithSectionMaterial& Section : Info->Sections)
		{
			FNoolithMeshMaterial Material;
			Material.Shader = Section.Shader;
			Material.Textures = Section.Textures;
			Material.Blend = static_cast<uint32>(Section.Blend);
			Material.Flags = static_cast<uint32>(Section.Flags);
			OutSectionMaterials.Add(Assets->GetMaterial(Material));
		}
		++ImportedMeshes;
		return Mesh;
	}

	// Imported before the materials were stored on the asset: read them from the .nmesh.
	FNoolithMeshData Data;
	FString Error;
	if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), Error))
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		return nullptr;
	}
	for (const FNoolithMeshSection& Section : Data.Sections)
	{
		OutSectionMaterials.Add(Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex))
			? Assets->GetMaterial(Data.Materials[Section.MaterialIndex]) : nullptr);
	}
	++ImportedMeshes;
	return Mesh;
}

UStaticMesh* ANoolithLevelActor::LoadImportedCollision(const FString& File)
{
	if (CVarNoolithLevelNanite.GetValueOnGameThread() == 0)
	{
		return nullptr;
	}
	FString Game;
	if (IConsoleVariable* GameVar = IConsoleManager::Get().FindConsoleVariable(TEXT("noolith.Game")))
	{
		Game = GameVar->GetString();
	}
	const FString Package = NoolithImportedAssets::LevelMeshPackage(Game, LevelName, File);
	UStaticMesh* Mesh = FPackageName::DoesPackageExist(Package) ? LoadObject<UStaticMesh>(nullptr, *NoolithImportedAssets::ObjectPath(Package)) : nullptr;
	// Imported by an older version (bushes still solid): build it at runtime instead.
	const UNoolithMeshInfo* Info = Mesh ? Mesh->GetAssetUserData<UNoolithMeshInfo>() : nullptr;
	return Info && Info->ImportVersion >= UNoolithMeshInfo::CurrentVersion ? Mesh : nullptr;
}

UStaticMesh* ANoolithLevelActor::LoadLevelMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials, FString& OutError,
	const FNoolithPreparedMesh* Prepared)
{
	if (UStaticMesh* Imported = LoadImportedMesh(File, OutSectionMaterials))
	{
		return Imported;
	}
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	UStaticMesh* Mesh = Assets ? Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), OutError, Prepared) : nullptr;
	if (Mesh)
	{
		// Built at runtime with one material slot per section (FNoolithMeshLoader::BuildStaticMesh),
		// already holding its material: the same per-section list the imported meshes give.
		for (int32 Slot = 0; Slot < Mesh->GetStaticMaterials().Num(); ++Slot)
		{
			OutSectionMaterials.Add(Mesh->GetMaterial(Slot));
		}
	}
	return Mesh;
}

void ANoolithLevelActor::AddCell(const TSharedPtr<FJsonObject>& Cell, const FNoolithPreparedMesh* Prepared)
{
	const FString File = Cell->GetStringField(TEXT("mesh"));
	FString Error;
	TArray<UMaterialInterface*> SectionMaterials;
	UStaticMesh* Mesh = LoadLevelMesh(File, SectionMaterials, Error, Prepared);
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(this);
	{
		const FNoolithLoadTimer Timer(TEXT("cell: component"));
		Component->SetStaticMesh(Mesh);
		for (int32 i = 0; i < SectionMaterials.Num(); ++i)
		{
			Component->SetMaterial(i, SectionMaterials[i]);
		}
		Component->SetMobility(EComponentMobility::Static);
		Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Component->SetupAttachment(Root);
		Component->RegisterComponent();
	}
	CellComponents.Add(Component);
	LevelBounds += Mesh->GetBoundingBox();
	Triangles += static_cast<int32>(Cell->GetNumberField(TEXT("triangles")));
	const FNoolithLoadTimer Timer(TEXT("cell: terrain scale and water grid"));
	FinishCellMaterials(File, Component, SectionMaterials);
}

void ANoolithLevelActor::FinishCellMaterials(const FString& File, UStaticMeshComponent* Component, const TArray<UMaterialInterface*>& SectionMaterials)
{
	auto IsBase = [](const UMaterialInterface* M, const TCHAR* Name)
	{
		const UMaterialInstance* Instance = Cast<UMaterialInstance>(M);
		return Instance && Instance->Parent && Instance->Parent->GetName() == Name;
	};
	TArray<int32> TerrainSlots, WaterSlots;
	for (int32 i = 0; i < SectionMaterials.Num(); ++i)
	{
		if (IsBase(SectionMaterials[i], TEXT("M_NoolithTerrain")) && !TerrainScaled.Contains(SectionMaterials[i]))
		{
			TerrainSlots.Add(i);
		}
		else if (IsBase(SectionMaterials[i], TEXT("M_NoolithWater")))
		{
			WaterSlots.Add(i);
		}
	}
	if (TerrainSlots.Num() == 0 && WaterSlots.Num() == 0)
	{
		return;
	}
	FNoolithMeshData Data;
	FString Error;
	if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), Error) || Data.Sections.Num() != SectionMaterials.Num())
	{
		return;
	}

	// Terrain: the detail textures are also projected from the sides on steep ground (triplanar).
	// The terrain's texture is mapped straight down onto it, so its scale (texture per cm) comes
	// from any three of its vertices.
	for (const int32 Slot : TerrainSlots)
	{
		const FNoolithMeshSection& Section = Data.Sections[Slot];
		const uint32 End = FMath::Min<uint32>(Section.FirstIndex + Section.IndexCount, static_cast<uint32>(Data.Indices.Num()));
		if (End < Section.FirstIndex + 3)
		{
			continue;
		}
		const uint32 A = Data.Indices[Section.FirstIndex];
		uint32 B = A, C = A;
		float Far = 0.0f;
		for (uint32 I = Section.FirstIndex; I < End; ++I)
		{
			const float D = FVector2f::DistSquared(FVector2f(Data.Positions[Data.Indices[I]]), FVector2f(Data.Positions[A]));
			if (D > Far)
			{
				Far = D;
				B = Data.Indices[I];
			}
		}
		const FVector2f PA(Data.Positions[A]), AB = FVector2f(Data.Positions[B]) - PA;
		float Area = 0.0f;
		for (uint32 I = Section.FirstIndex; I < End; ++I)
		{
			const float Cross = FMath::Abs(FVector2f::CrossProduct(AB, FVector2f(Data.Positions[Data.Indices[I]]) - PA));
			if (Cross > Area)
			{
				Area = Cross;
				C = Data.Indices[I];
			}
		}
		if (Area < 1.0f)
		{
			continue;
		}
		// uv = M (x, y) + offset: M from the edges A->B and A->C.
		const FVector2f E1 = AB, E2 = FVector2f(Data.Positions[C]) - PA;
		const FVector2f T1 = Data.UV0[B] - Data.UV0[A], T2 = Data.UV0[C] - Data.UV0[A];
		const float WorldDet = E1.X * E2.Y - E1.Y * E2.X;
		const float UVDet = T1.X * T2.Y - T1.Y * T2.X;
		const float UVPerCm = FMath::Sqrt(FMath::Abs(UVDet / WorldDet));
		if (UMaterialInstanceDynamic* Instance = Cast<UMaterialInstanceDynamic>(SectionMaterials[Slot]))
		{
			Instance->SetScalarParameterValue(TEXT("TerrainUVPerCm"), UVPerCm);
			TerrainScaled.Add(Instance);
		}
	}

	// Water: drawn by its own component, which casts no shadow (an opaque single layer water
	// surface would otherwise shade everything under it), and hidden in the cell's.
	if (WaterSlots.Num() == 0)
	{
		return;
	}
	// The game's water is a few big flat triangles. Rebuilt as an even grid (noolith.WaterDetail
	// apart), so the material can move it with the waves (shadows and reflections then fall on a
	// real moving surface). The grid's points are on one lattice for the whole level, so
	// neighbouring triangles and cells share them and the surface has no cracks; a grid square
	// belongs to the water if its middle is on one of the water's triangles.
	const float Spacing = FMath::Clamp(CVarNoolithWaterDetail.GetValueOnGameThread(), 25.0f, 1000.0f);
	FNoolithMeshData Water;
	Water.Flags = 0;
	TArray<UMaterialInterface*> WaterMaterials;
	for (const int32 Slot : WaterSlots)
	{
		const FNoolithMeshSection& Section = Data.Sections[Slot];
		FNoolithMeshSection& Out = Water.Sections.AddDefaulted_GetRef();
		Out.FirstIndex = static_cast<uint32>(Water.Indices.Num());
		Out.MaterialIndex = static_cast<uint32>(Water.Materials.Num());
		Water.Materials.Add(Data.Materials.IsValidIndex(static_cast<int32>(Section.MaterialIndex)) ? Data.Materials[Section.MaterialIndex] : FNoolithMeshMaterial());
		WaterMaterials.Add(SectionMaterials[Slot]);

		TMap<FIntVector, uint32> Points; // (x, y, height in 10 cm) -> vertex
		TSet<FIntVector> Squares;
		auto Point = [&](int32 X, int32 Y, float Z, int32 Level) -> uint32
		{
			const FIntVector Key(X, Y, Level);
			if (const uint32* Found = Points.Find(Key))
			{
				return *Found;
			}
			const uint32 Index = static_cast<uint32>(Water.Positions.Num());
			const FVector3f P(X * Spacing, Y * Spacing, Z);
			Water.Positions.Add(P);
			Water.Normals.Add(FVector3f::UpVector);
			Water.Tangents.Add(FVector4f(1, 0, 0, 1));
			Water.UV0.Add(FVector2f(P.X, P.Y) * 0.001f);
			Water.UV1.Add(FVector2f::ZeroVector);
			Water.Colors.Add(FColor::White);
			Water.Bounds += P;
			Points.Add(Key, Index);
			return Index;
		};
		const uint32 End = FMath::Min<uint32>(Section.FirstIndex + Section.IndexCount, static_cast<uint32>(Data.Indices.Num()));
		for (uint32 I = Section.FirstIndex; I + 2 < End; I += 3)
		{
			const FVector3f& A = Data.Positions[Data.Indices[I]];
			const FVector3f& B = Data.Positions[Data.Indices[I + 1]];
			const FVector3f& C = Data.Positions[Data.Indices[I + 2]];
			const float D = (B.Y - C.Y) * (A.X - C.X) + (C.X - B.X) * (A.Y - C.Y);
			if (FMath::Abs(D) < 1.0f)
			{
				continue; // seen edge-on from above: not a water surface
			}
			// The triangle's plane: z = A.z + (x - A.x) Gx + (y - A.y) Gy
			const FVector3f N = FVector3f::CrossProduct(B - A, C - A);
			const float Gx = -N.X / N.Z, Gy = -N.Y / N.Z;
			const int32 Level = FMath::RoundToInt((A.Z + B.Z + C.Z) / 30.0f); // 10 cm
			const int32 X0 = FMath::FloorToInt(FMath::Min3(A.X, B.X, C.X) / Spacing), X1 = FMath::CeilToInt(FMath::Max3(A.X, B.X, C.X) / Spacing);
			const int32 Y0 = FMath::FloorToInt(FMath::Min3(A.Y, B.Y, C.Y) / Spacing), Y1 = FMath::CeilToInt(FMath::Max3(A.Y, B.Y, C.Y) / Spacing);
			int32 Made = 0;
			for (int32 GY = Y0; GY < Y1; ++GY)
			{
				for (int32 GX = X0; GX < X1; ++GX)
				{
					const float PX = (GX + 0.5f) * Spacing, PY = (GY + 0.5f) * Spacing;
					const float U = ((B.Y - C.Y) * (PX - C.X) + (C.X - B.X) * (PY - C.Y)) / D;
					const float V = ((C.Y - A.Y) * (PX - C.X) + (A.X - C.X) * (PY - C.Y)) / D;
					if (U < 0.0f || V < 0.0f || U + V > 1.0f)
					{
						continue;
					}
					bool bNew = false;
					Squares.Add(FIntVector(GX, GY, Level), &bNew);
					if (!bNew)
					{
						continue; // another of this water's triangles already covers it
					}
					auto Z = [&](int32 X, int32 Y) { return A.Z + (X * Spacing - A.X) * Gx + (Y * Spacing - A.Y) * Gy; };
					const uint32 P00 = Point(GX, GY, Z(GX, GY), Level), P10 = Point(GX + 1, GY, Z(GX + 1, GY), Level);
					const uint32 P01 = Point(GX, GY + 1, Z(GX, GY + 1), Level), P11 = Point(GX + 1, GY + 1, Z(GX + 1, GY + 1), Level);
					// Unreal's winding (FNoolithMeshData holds triangles as the loader turned them round:
					// clockwise seen from above).
					Water.Indices.Append({P00, P11, P10, P00, P01, P11});
					++Made;
				}
			}
			if (Made == 0)
			{
				// Smaller than a grid square (a puddle): keep the game's triangle.
				const uint32 First = static_cast<uint32>(Water.Positions.Num());
				for (const FVector3f& P : {A, B, C})
				{
					Water.Positions.Add(P);
					Water.Normals.Add(FVector3f::UpVector);
					Water.Tangents.Add(FVector4f(1, 0, 0, 1));
					Water.UV0.Add(FVector2f(P.X, P.Y) * 0.001f);
					Water.UV1.Add(FVector2f::ZeroVector);
					Water.Colors.Add(FColor::White);
					Water.Bounds += P;
				}
				Water.Indices.Append({First, First + 1, First + 2});
			}
		}
		Out.IndexCount = static_cast<uint32>(Water.Indices.Num()) - Out.FirstIndex;
	}
	if (Water.Indices.Num() == 0)
	{
		return;
	}
	UStaticMesh* WaterMesh = FNoolithMeshLoader::BuildStaticMesh(Water, WaterMaterials, FPaths::GetBaseFilename(File) + TEXT("_water"), this, Error);
	if (!WaterMesh)
	{
		return;
	}
	UStaticMeshComponent* WaterComponent = NewObject<UStaticMeshComponent>(this);
	WaterComponent->SetStaticMesh(WaterMesh);
	for (int32 i = 0; i < WaterMaterials.Num(); ++i)
	{
		WaterComponent->SetMaterial(i, WaterMaterials[i]);
	}
	WaterComponent->SetMobility(EComponentMobility::Static);
	WaterComponent->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	WaterComponent->SetCastShadow(false);
	WaterComponent->bAffectDistanceFieldLighting = false;
	WaterComponent->SetupAttachment(Root);
	WaterComponent->RegisterComponent();
	CellComponents.Add(WaterComponent);
	if (UMaterialInterface* Hidden = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithHidden.M_NoolithHidden"), nullptr, LOAD_NoWarn | LOAD_Quiet))
	{
		for (const int32 Slot : WaterSlots)
		{
			Component->SetMaterial(Slot, Hidden);
		}
	}
}

void ANoolithLevelActor::AddTree(const TSharedPtr<FJsonObject>& Tree)
{
	const FString File = Tree->GetStringField(TEXT("mesh"));
	FString Error;
	TArray<UMaterialInterface*> SectionMaterials;
	UStaticMesh* Mesh = LoadLevelMesh(File, SectionMaterials, Error);
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	UHierarchicalInstancedStaticMeshComponent* Component = NewObject<UHierarchicalInstancedStaticMeshComponent>(this);
	Component->SetStaticMesh(Mesh);
	for (int32 i = 0; i < SectionMaterials.Num(); ++i)
	{
		Component->SetMaterial(i, SectionMaterials[i]);
	}
	Component->SetMobility(EComponentMobility::Static);
	Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Component->SetupAttachment(Root);
	Component->RegisterComponent();

	TArray<FTransform> Transforms;
	for (const TSharedPtr<FJsonValue>& InstanceValue : Tree->GetArrayField(TEXT("instances")))
	{
		const TArray<TSharedPtr<FJsonValue>>& M = InstanceValue->AsArray();
		if (M.Num() != 12)
		{
			continue;
		}
		// Rows: X, Y, Z axes, translation (row-vector convention, like FMatrix)
		const FVector AxisX(M[0]->AsNumber(), M[1]->AsNumber(), M[2]->AsNumber());
		const FVector AxisY(M[3]->AsNumber(), M[4]->AsNumber(), M[5]->AsNumber());
		const FVector AxisZ(M[6]->AsNumber(), M[7]->AsNumber(), M[8]->AsNumber());
		const FVector Origin(M[9]->AsNumber(), M[10]->AsNumber(), M[11]->AsNumber());
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);
		Transforms.Add(FTransform(Matrix));
	}
	Component->AddInstances(Transforms, false);
	TreeComponents.Add(Component);
	TreeInstances += Transforms.Num();
}

void ANoolithLevelActor::AddCollision(const FString& File)
{
	// Imported with noolith.ImportNanite: collision already cooked, just add a hidden component.
	if (UStaticMesh* Imported = LoadImportedCollision(File))
	{
		UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(this);
		Component->SetStaticMesh(Imported);
		Component->SetMobility(EComponentMobility::Static);
		Component->SetVisibility(false);
		Component->SetHiddenInGame(true);
		Component->SetCastShadow(false);
		Component->bVisibleInRayTracing = false;
		Component->bAffectDistanceFieldLighting = false;
		Component->bAffectDynamicIndirectLighting = false;
		Component->SetCollisionEnabled(ECollisionEnabled::QueryAndPhysics);
		Component->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
		Component->SetupAttachment(Root);
		Component->RegisterComponent();
		CollisionTriangles += Imported->GetNumTriangles(0);
		++ImportedMeshes;
		return;
	}

	// Hidden procedural mesh with complex collision, cooked at runtime.
	FNoolithMeshData Data;
	FString Error;
	{
		const FNoolithLoadTimer ReadTimer(TEXT("collision: read .nmesh"));
		if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), Error))
		{
			UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
			++Failed;
			return;
		}
	}
	// Bushes and grass are walk-through in the game: no collision for them.
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld()))
	{
		NoolithRemovePassableTriangles(Data, Surfaces->GetMaterials());
	}
	if (Data.Indices.Num() == 0)
	{
		return;
	}

	TArray<FVector> Vertices;
	Vertices.Reserve(Data.Positions.Num());
	for (const FVector3f& P : Data.Positions)
	{
		Vertices.Add(FVector(P));
	}
	TArray<int32> Triangles32;
	Triangles32.Reserve(Data.Indices.Num());
	for (uint32 Index : Data.Indices)
	{
		Triangles32.Add(static_cast<int32>(Index));
	}

	UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(this);
	// Cooked on worker threads while the rest of the level is built. The level waits for every cell
	// before the props (IsCollisionCooked): loose objects start falling as soon as they're placed,
	// and onto ground that wasn't cooked yet they fell into it and were thrown out.
	Component->bUseAsyncCooking = true;
	// Never drawn: an invisible component isn't added to the scene at all, so its triangles aren't
	// sent to the graphics card (collision doesn't depend on visibility).
	Component->SetVisibility(false);
	Component->SetHiddenInGame(true);
	Component->SetCastShadow(false);
	Component->SetupAttachment(Root);
	Component->RegisterComponent();
	{
		const FNoolithLoadTimer Timer(TEXT("collision: start cooking (CreateMeshSection)"));
		Component->CreateMeshSection(0, Vertices, Triangles32, {}, {}, {}, {}, true);
	}
	Component->SetMeshSectionVisible(0, false);
	Component->SetCollisionEnabled(ECollisionEnabled::QueryAndPhysics);
	Component->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
	CollisionComponents.Add(Component);
	CollisionTriangles += Triangles32.Num() / 3;
}

bool ANoolithLevelActor::IsCollisionCooked() const
{
	// An async cook swaps the cooked body setup in when it's done (UProceduralMeshComponent::
	// FinishPhysicsAsyncCook); until then the component's own is the empty one it was made with.
	for (const UProceduralMeshComponent* Component : CollisionComponents)
	{
		if (Component && (!Component->ProcMeshBodySetup || Component->ProcMeshBodySetup->TriMeshGeometries.Num() == 0))
		{
			return false;
		}
	}
	return true;
}

void ANoolithLevelActor::AddLights(const TArray<TSharedPtr<FJsonValue>>& LightValues)
{
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	for (int32 Index = 0; Index < LightValues.Num(); ++Index)
	{
		const TSharedPtr<FJsonObject> Light = LightValues[Index]->AsObject();
		if (static_cast<int32>(Light->GetNumberField(TEXT("type"))) == 3)
		{
			continue; // the game's sun: Unreal's sun and sky light the level instead
		}

		// X-Ray loads every other static level light as a point light (spots included).
		FNoolithLampData Data;
		Data.Index = Index;
		const FVector Color = ReadVector(Light->GetArrayField(TEXT("color")));
		Data.Color = FLinearColor(static_cast<float>(Color.X), static_cast<float>(Color.Y), static_cast<float>(Color.Z));
		Data.Position = ReadVector(Light->GetArrayField(TEXT("position")));
		Data.Range = static_cast<float>(Light->GetNumberField(TEXT("range")));
		int32 Controller = INDEX_NONE;
		if (Light->TryGetNumberField(TEXT("controller"), Controller))
		{
			Data.Controller = Controller;
		}

		FActorSpawnParameters Params;
		Params.Owner = this;
		ANoolithLamp* Lamp = World->SpawnActor<ANoolithLamp>(Data.Position, FRotator::ZeroRotator, Params);
		if (!Lamp)
		{
			++Failed;
			continue;
		}
		Lamp->Setup(Data);
		Lamp->AttachToActor(this, FAttachmentTransformRules::KeepWorldTransform);
		Lamps.Add(Lamp);
		++Lights;
	}
}

void ANoolithLevelActor::RemoveMapGround()
{
	// Clear the map the level loads into of Unreal's own content (template floors, cubes, planes,
	// landscapes, blocking volumes, ...), whose meshes and collision would get in the way of the
	// game's level. Kept: Noolith's own actors, the player and game framework, and the sun, sky and
	// fog (no collision; the day/night cycle drives them).
	UWorld* World = GetWorld();
	if (!World)
	{
		return;
	}
	for (TActorIterator<AActor> It(World); It; ++It)
	{
		AActor* Actor = *It;
		if (Actor == this || Actor->GetOwner() == this || Actor->Tags.Contains(TEXT("Noolith")) ||
			Actor->GetClass()->GetName().StartsWith(TEXT("Noolith")) ||
			Actor->IsA<AInfo>() ||            // world settings, game mode/state, sky light, height fog, ...
			Actor->IsA<AController>() || Actor->IsA<APawn>() || Actor->IsA<AHUD>() ||
			Actor->IsA<APlayerCameraManager>() || Actor->IsA<APlayerStart>() ||
			Actor->IsA<ALight>() || Actor->IsA<ASkyAtmosphere>() || Actor->IsA<ABrush>())
		{
			continue;
		}
		// Only things that can be seen or collided with.
		bool bHasPrimitive = false;
		Actor->ForEachComponent<UPrimitiveComponent>(false, [&bHasPrimitive](const UPrimitiveComponent*) { bHasPrimitive = true; });
		if (!bHasPrimitive)
		{
			continue;
		}
		Actor->SetActorHiddenInGame(true);
		Actor->SetActorEnableCollision(false);
		Actor->Destroy(); // some (landscapes) can't be destroyed while playing: hidden and without collision either way
	}
	// Brushes (BSP) are baked into the level: switch their collision off.
	for (TActorIterator<ABrush> It(World); It; ++It)
	{
		const UBrushComponent* Brush = It->GetBrushComponent();
		if (Brush && (!It->IsA<AVolume>() || Brush->IsCollisionEnabled()))
		{
			It->SetActorEnableCollision(false);
			It->SetActorHiddenInGame(true);
		}
	}
	if (World->PersistentLevel && World->PersistentLevel->Model)
	{
		// The level's BSP geometry itself (template floors made of brushes).
		for (UModelComponent* ModelComponent : World->PersistentLevel->ModelComponents)
		{
			if (ModelComponent && ModelComponent->IsCollisionEnabled())
			{
				ModelComponent->SetCollisionEnabled(ECollisionEnabled::NoCollision);
				ModelComponent->SetVisibility(false);
			}
		}
	}
}

TArray<ANoolithLevelActor::FPropGroup> ANoolithLevelActor::ReadSpawn()
{
	TArray<FPropGroup> Groups;
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.spawn"))))
	{
		return Groups;
	}
	const std::unique_ptr<NoolithLevelSpawn, decltype(&noolith_level_spawn_free)> LevelSpawn(
		noolith_level_spawn_read(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}), &noolith_level_spawn_free);
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString DataDir = Assets ? Assets->GetGameDataDir() : FString();

	// The entity's model is one of the strings in its state: the first that names a converted model.
	// Level-embedded models ("meshes\\brkbl#0.ogf") live under levels/<name>/meshes.
	TMap<FString, bool> Exists;
	auto FindModel = [&](const TArray<FString>& Strings) -> FString
	{
		for (const FString& Raw : Strings)
		{
			FString S = Raw.ToLower().Replace(TEXT("\\"), TEXT("/"));
			if (S.EndsWith(TEXT(".ogf")))
			{
				S.LeftChopInline(4);
			}
			if (S.Len() < 3 || S.Contains(TEXT(" ")) || S.Contains(TEXT("..")))
			{
				continue;
			}
			const FString Candidates[2] = {
				S.StartsWith(TEXT("meshes/")) ? FString::Printf(TEXT("levels/%s/%s"), *LevelName, *S) : TEXT("meshes/") + S,
				S,
			};
			for (const FString& C : Candidates)
			{
				bool* Known = Exists.Find(C);
				const bool bFile = Known ? *Known : Exists.Add(C, IFileManager::Get().FileExists(*FPaths::Combine(DataDir, C + TEXT(".nmesh"))));
				if (bFile)
				{
					return C;
				}
			}
		}
		return FString();
	};

	// Physic objects and hanging lamps (by their section's class) move with physics.
	PhysicSpawns.Reset();
	LevelItems.Reset();
	LevelZones.Reset();
	// Inventory items (sections with an inventory icon) lie there to be picked up.
	const TSharedPtr<const FNoolithGameConfig> ItemConfig = FNoolithGameConfig::Get(DataDir);
	const TSharedPtr<const FNoolithGameConfig> Config = NoolithPhysicsEnabled() ? FNoolithGameConfig::Get(DataDir) : TSharedPtr<const FNoolithGameConfig>();
	auto ParseFixedBones = [](const FString& List)
	{
		TArray<FString> Names;
		List.ParseIntoArray(Names, TEXT(","), true);
		TArray<FName> Bones;
		for (const FString& Name : Names)
		{
			const FString Trimmed = Name.TrimStartAndEnd().ToLower();
			if (!Trimmed.IsEmpty())
			{
				Bones.Add(FName(*Trimmed));
			}
		}
		return Bones;
	};

	TMap<FString, int32> GroupOf;
	const size_t ObjectCount = LevelSpawn ? noolith_level_spawn_count(LevelSpawn.get()) : 0;
	for (size_t ObjectIndex = 0; ObjectIndex < ObjectCount; ++ObjectIndex)
	{
		// Its text and state live in the spawn until the next object is got.
		NoolithSpawnObject O;
		if (!noolith_level_spawn_get(LevelSpawn.get(), ObjectIndex, &O))
		{
			continue;
		}
		const FString Section = NoolithToString(O.section).ToLower();
		const FVector Location(O.position[0], O.position[1], O.position[2]);
		const float* M = O.transform;
		if (Section == TEXT("actor"))
		{
			PlayerStart = Location;
			PlayerStartYaw = static_cast<float>(FMath::RadiansToDegrees(FMath::Atan2(M[1], M[0]))); // the model's forward axis
			bHasPlayerStart = true;
			continue;
		}
		if (O.parent != 0xFFFF)
		{
			continue; // inside an inventory
		}
		// Anomalies (by their section's class), with their shapes and power from their state.
		FString ZoneClass;
		if (ItemConfig && O.state.size > 0 && ItemConfig->Value(Section, TEXT("class"), ZoneClass))
		{
			const FNoolithUtf8 ZoneClassText(ZoneClass);
			if (noolith_zone_kind_of_class(ZoneClassText.Str()) >= 0)
			{
				const FVector ZoneX(M[0], M[1], M[2]), ZoneY(M[3], M[4], M[5]), ZoneZ(M[6], M[7], M[8]), ZoneOrigin(M[9], M[10], M[11]);
				FMatrix ZoneMatrix = FMatrix::Identity;
				ZoneMatrix.SetAxes(&ZoneX, &ZoneY, &ZoneZ, &ZoneOrigin);
				FNoolithLevelZone Zone;
				if (NoolithMakeLevelZone(ItemConfig->GetIni(), Section, O.state, O.version, FTransform(ZoneMatrix), O.angles, Zone))
				{
					if (!Zone.Visual.IsEmpty())
					{
						Zone.Model = FindModel({Zone.Visual});
					}
					LevelZones.Add(MoveTemp(Zone));
				}
				continue;
			}
		}
		TArray<FString> Strings;
		noolith_level_spawn_each_string(LevelSpawn.get(), ObjectIndex, [](void* User, NoolithStr Text)
		{
			static_cast<TArray<FString>*>(User)->Add(NoolithToString(Text));
		}, &Strings);
		const FString Model = FindModel(Strings);
		// People and monsters come from all.spawn and the simulation (NoolithLevelPopulation), which
		// hold the same ones: not twice.
		if (Model.IsEmpty() || Model.StartsWith(TEXT("meshes/actors/")) || Model.StartsWith(TEXT("meshes/monsters/")))
		{
			continue;
		}
		const FVector AxisX(M[0], M[1], M[2]), AxisY(M[3], M[4], M[5]), AxisZ(M[6], M[7], M[8]), Origin(M[9], M[10], M[11]);
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);

		FString GridX;
		if (ItemConfig && ItemConfig->Value(Section, TEXT("inv_grid_x"), GridX))
		{
			FNoolithLevelItem& Item = LevelItems.AddDefaulted_GetRef();
			Item.Section = Section;
			Item.Model = Model;
			Item.Where = FTransform(Matrix);
			Item.SpawnKey = FString::Printf(TEXT("%s:%u"), *LevelName.ToLower(), static_cast<uint32>(O.id));
			continue;
		}

		FString ClassName;
		const ENoolithEntityKind Kind = Config && O.state.size > 0 && Config->Value(Section, TEXT("class"), ClassName)
			? NoolithEntityKind(ClassName) : ENoolithEntityKind::Other;
		if (Kind == ENoolithEntityKind::PhysicObject)
		{
			FNoolithPhysicObjectState State;
			if (NoolithReadPhysicObjectState(reinterpret_cast<const uint8*>(O.state.data), static_cast<int64>(O.state.size), O.version, State))
			{
				FPhysicSpawn& Spawn = PhysicSpawns.AddDefaulted_GetRef();
				Spawn.Model = Model;
				Spawn.Transform = FTransform(Matrix);
				Spawn.Settings.Type = State.Type;
				Spawn.Settings.Mass = State.Mass;
				Spawn.Settings.FixedBones = ParseFixedBones(State.FixedBones);
				Spawn.bAwake = (State.SkeletonFlags & FNoolithPhysicObjectState::Active) != 0;
				continue;
			}
		}
		else if (Kind == ENoolithEntityKind::HangingLamp)
		{
			TSharedPtr<FNoolithHangingLampState> Lamp = MakeShared<FNoolithHangingLampState>();
			if (NoolithReadHangingLampState(reinterpret_cast<const uint8*>(O.state.data), static_cast<int64>(O.state.size), O.version, *Lamp))
			{
				FPhysicSpawn& Spawn = PhysicSpawns.AddDefaulted_GetRef();
				Spawn.Model = Model;
				Spawn.Transform = FTransform(Matrix);
				Spawn.Settings.Type = 3;
				Spawn.Settings.FixedBones = ParseFixedBones(Lamp->FixedBones);
				Spawn.bSimulate = (Lamp->Flags & FNoolithHangingLampState::Physic) != 0;
				Spawn.Lamp = Lamp;
				continue;
			}
		}

		int32& Index = GroupOf.FindOrAdd(Model, INDEX_NONE);
		if (Index == INDEX_NONE)
		{
			Index = Groups.Num();
			Groups.AddDefaulted_GetRef().Mesh = Model;
		}
		Groups[Index].Instances.Add(FTransform(Matrix));
	}
	return Groups;
}

void ANoolithLevelActor::AddPhysicObject(const FPhysicSpawn& Spawn)
{
	UWorld* World = GetWorld();
	FActorSpawnParameters Params;
	Params.Owner = this;
	ANoolithPhysicObject* Object = World ? World->SpawnActor<ANoolithPhysicObject>(ANoolithPhysicObject::StaticClass(), Spawn.Transform, Params) : nullptr;
	if (!Object)
	{
		++Failed;
		return;
	}
	if (!Object->Setup(Spawn.Model, Spawn.Settings, Spawn.bAwake, Spawn.bSimulate))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: physic object %s could not be built"), *Spawn.Model);
		Object->Destroy();
		++Failed;
		return;
	}
	if (Spawn.Lamp.IsValid())
	{
		Object->AddLamp(*Spawn.Lamp);
	}
	PhysicObjects.Add(Object);
	++Props;
}

void ANoolithLevelActor::AddProps(const FPropGroup& Group)
{
	// Skinned models with motions (people, monsters, animated props) are animated skeletal meshes.
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	if (Skeletal && Skeletal->IsAnimated(Group.Mesh))
	{
		UWorld* World = GetWorld();
		for (const FTransform& T : Group.Instances)
		{
			FActorSpawnParameters Params;
			Params.Owner = this;
			ANoolithAnimatedModel* Model = World ? World->SpawnActor<ANoolithAnimatedModel>(ANoolithAnimatedModel::StaticClass(), T, Params) : nullptr;
			if (Model && Model->Setup(Group.Mesh))
			{
				Model->AttachToActor(this, FAttachmentTransformRules::KeepWorldTransform);
				AnimatedModels.Add(Model);
				++Props;
			}
			else if (Model)
			{
				Model->Destroy();
				++Failed;
			}
		}
		return;
	}
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	FString Error;
	UStaticMesh* Mesh = Assets ? Assets->LoadMesh(Group.Mesh, Error) : nullptr;
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: prop %s: %s"), *Group.Mesh, *Error);
		++Failed;
		return;
	}
	UInstancedStaticMeshComponent* Component = NewObject<UInstancedStaticMeshComponent>(this);
	Component->SetStaticMesh(Mesh);
	Component->SetMobility(EComponentMobility::Static);
	Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Component->SetupAttachment(Root);
	Component->RegisterComponent();
	Component->AddInstances(Group.Instances, false, true);
	PropComponents.Add(Component);
	Props += Group.Instances.Num();

	// Something to bump into for anything bigger than a bottle (the runtime meshes have no
	// collision of their own): a box around the model.
	const FBox Box = Mesh->GetBoundingBox();
	const FVector Size = Box.GetSize();
	// Doors that aren't physic objects get none: they can't swing open, and a closed one would block the way.
	if (Size.Z > 30.0f && FMath::Max(Size.X, Size.Y) > 40.0f && !Group.Mesh.Contains(TEXT("/door")))
	{
		for (const FTransform& T : Group.Instances)
		{
			UBoxComponent* Collider = NewObject<UBoxComponent>(this);
			Collider->SetBoxExtent(Box.GetExtent());
			Collider->SetWorldTransform(FTransform(T.GetRotation(), T.TransformPosition(Box.GetCenter()), T.GetScale3D()));
			Collider->SetMobility(EComponentMobility::Static);
			Collider->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
			Collider->SetupAttachment(Root);
			Collider->RegisterComponent();
			PropColliders.Add(Collider);
		}
	}
}

void ANoolithLevelActor::AddGrass()
{
	Grass = NewObject<UNoolithGrassComponent>(this);
	Grass->SetupAttachment(Root);
	Grass->RegisterComponent();
	if (!Grass->Setup(LevelDir, LevelName))
	{
		Grass->DestroyComponent();
		Grass = nullptr;
		return;
	}
	Grass->SetComponentTickEnabled(true);
}

void ANoolithLevelActor::AddLevelPeople()
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!bPeopleFromALife || !Assets)
	{
		return;
	}
	bPeopleFromALife = false;
	for (const FNoolithPlacement& Placement : NoolithLevelPopulation(Assets->GetGameDataDir(), LevelName))
	{
		AddPerson(Placement);
	}
}

void ANoolithLevelActor::AddPerson(const FNoolithPlacement& Placement)
{
	UNoolithSkeletalSubsystem* Skeletal = UNoolithSkeletalSubsystem::Get(this);
	UWorld* World = GetWorld();
	if (!Skeletal || !World || !Skeletal->IsAnimated(Placement.Model))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: %s: no animated model %s"), *Placement.Name, *Placement.Model);
		return;
	}
	// On the floor under the spot the game gives (an AI node, on the ground already, so look a
	// metre up at most: not onto the deck above someone below it).
	FTransform Where = Placement.Where;
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World))
	{
		FNoolithSurfaceHit Hit;
		if (Surfaces->FindSurface(Where.GetLocation(), 100.0f, 500.0f, Hit, ENoolithSurfaceSkip::Passable))
		{
			Where.SetLocation(FVector(Where.GetLocation().X, Where.GetLocation().Y, Hit.GroundZ));
		}
	}
	FActorSpawnParameters Params;
	Params.Owner = this;
	ANoolithAnimatedModel* Model = World->SpawnActor<ANoolithAnimatedModel>(ANoolithAnimatedModel::StaticClass(), Where, Params);
	if (Model && Model->Setup(Placement.Model))
	{
#if WITH_EDITOR
		Model->SetActorLabel(Placement.Name);
#endif
		Model->AttachToActor(this, FAttachmentTransformRules::KeepWorldTransform);
		AnimatedModels.Add(Model);
		++People;
		// Alive: its spawn section's condition, a body bullets hit.
		if (UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this))
		{
			if (const TSharedPtr<const FNoolithGameConfig> Config = FNoolithGameConfig::Get(Assets->GetGameDataDir()))
			{
				UNoolithHealthComponent::AddTo(Model, Placement.Section, Config->GetIni());
			}
		}
	}
	else if (Model)
	{
		Model->Destroy();
		++Failed;
	}
}

void ANoolithLevelActor::AddParticles()
{
	TArray<uint8> Bytes;
	UWorld* World = GetWorld();
	if (!World || !FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.ps_static"))))
	{
		return;
	}
	const std::unique_ptr<NoolithStaticParticles, decltype(&noolith_static_particles_free)> Statics(
		noolith_static_particles_read(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}), &noolith_static_particles_free);
	const size_t Count = Statics ? noolith_static_particles_count(Statics.get()) : 0;
	for (size_t Index = 0; Index < Count; ++Index)
	{
		NoolithStr EffectName;
		float M[12];
		if (!noolith_static_particles_get(Statics.get(), Index, &EffectName, M))
		{
			continue;
		}
		const FString Name = NoolithToString(EffectName);
		const FVector AxisX(M[0], M[1], M[2]), AxisY(M[3], M[4], M[5]), AxisZ(M[6], M[7], M[8]), Origin(M[9], M[10], M[11]);
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);
		FActorSpawnParameters Params;
		Params.Owner = this;
		// Level_load.cpp: transform.c.y += 0.01f; the whole matrix (scale too) goes to UpdateParent.
		FTransform Where(Matrix);
		Where.AddToTranslation(FVector(0.0, 0.0, 1.0));
		ANoolithParticles* Effect = World->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), Where, Params);
		// (X-Ray keeps static effects once they have finished: they're never played again)
		if (Effect && Effect->Play(Name, true))
		{
			Effect->AttachToActor(this, FAttachmentTransformRules::KeepWorldTransform);
			Particles.Add(Effect);
		}
		else if (Effect)
		{
			Effect->Destroy();
		}
	}
}

void ANoolithLevelActor::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld()))
	{
		Surfaces->ClearLevel();
	}
	if (UNoolithItemSubsystem* ItemSubsystem = UNoolithItemSubsystem::Get(GetWorld()))
	{
		ItemSubsystem->ClearLevel();
	}
	if (UNoolithAnomalySubsystem* Anomalies = UNoolithAnomalySubsystem::Get(GetWorld()))
	{
		Anomalies->ClearLevel();
	}
	for (ANoolithParticles* Effect : Particles)
	{
		if (IsValid(Effect))
		{
			Effect->Destroy();
		}
	}
	Particles.Reset();
	for (ANoolithAnimatedModel* Model : AnimatedModels)
	{
		if (IsValid(Model))
		{
			Model->Destroy();
		}
	}
	AnimatedModels.Reset();
	for (ANoolithPhysicObject* Object : PhysicObjects)
	{
		if (IsValid(Object))
		{
			Object->Destroy();
		}
	}
	PhysicObjects.Reset();
	if (UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(GetWorld()))
	{
		Sound->ClearLevelSounds();
	}
	for (ANoolithLamp* Lamp : Lamps)
	{
		if (IsValid(Lamp))
		{
			Lamp->Destroy();
		}
	}
	Lamps.Reset();
	// The caches let go of what this level loaded; the garbage collector frees it with the level.
	if (UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this))
	{
		Assets->ReleaseLevel(LevelName);
	}
	Super::EndPlay(EndPlayReason);
}
