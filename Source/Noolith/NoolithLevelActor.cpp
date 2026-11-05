#include "NoolithLevelActor.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"
#include "NoolithProgress.h"
#include "NoolithImportedAssets.h"
#include "NoolithMeshInfo.h"
#include "NoolithLamp.h"
#include "NoolithSound.h"
#include "NoolithSurfaces.h"
#include "NoolithGrass.h"
#include "NoolithParticles.h"

#include "NoolithData/LevelSpawn.h"
#include "NoolithData/GameMaterials.h"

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
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/PackageName.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"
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

static TAutoConsoleVariable<int32> CVarNoolithLevelProps(
	TEXT("noolith.LevelProps"),
	1,
	TEXT("Place the level's props from level.spawn: boxes, barrels, furniture, items, doors, lamps (0 = off). Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelNanite(
	TEXT("noolith.LevelNanite"),
	1,
	TEXT("Use level meshes imported in the editor with noolith.ImportNanite when they exist (0 = always build meshes at runtime). ")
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

	// One work item per cell, tree type and collision cell; RunOnGameThread spreads them over
	// frames so the screen keeps updating.
	TArray<FNoolithWorkItem> Work;
	for (const TSharedPtr<FJsonValue>& Value : Json->GetArrayField(TEXT("cells")))
	{
		const TSharedPtr<FJsonObject> Cell = Value->AsObject();
		Work.Add({TEXT("geometry"), [this, Cell]() { AddCell(Cell); }});
	}
	for (const TSharedPtr<FJsonValue>& Value : Json->GetArrayField(TEXT("trees")))
	{
		const TSharedPtr<FJsonObject> Tree = Value->AsObject();
		Work.Add({TEXT("trees"), [this, Tree]() { AddTree(Tree); }});
	}
	if (CVarNoolithLevelCollision.GetValueOnGameThread() != 0)
	{
		for (const TSharedPtr<FJsonValue>& Value : Json->GetArrayField(TEXT("collision")))
		{
			const FString File = Value->AsString();
			Work.Add({TEXT("collision"), [this, File]() { AddCollision(File); }});
		}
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
			Work.Add({TEXT("props"), [this, Group = MoveTemp(Group)]() { AddProps(Group); }});
		}
	}
	Work.Add({TEXT("grass"), [this]() { AddGrass(); }});
	Work.Add({TEXT("particles"), [this]() { AddParticles(); }});

	bBuilding = true;
	FNoolithProgress::RunOnGameThread(TEXT("Loading ") + LevelName, MoveTemp(Work), [this, OnBuilt]() -> FString
	{
		bBuilding = false;
		const FString Summary = FString::Printf(
			TEXT("%d cells (%d triangles), %d tree types (%d instances), %d collision triangles, %d lights, %d props, %d particle effects, %d failed, %d meshes from noolith.ImportNanite%s"),
			CellComponents.Num(), Triangles, TreeComponents.Num(), TreeInstances, CollisionTriangles, Lights, Props, Particles.Num(), Failed, ImportedMeshes,
			bHasPlayerStart ? TEXT(", player start from level.spawn") : TEXT(""));
		if (CellComponents.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Level %s has no geometry."), *LevelName);
		}
		if (UNoolithSoundSubsystem* Sound = UNoolithSoundSubsystem::Get(GetWorld()))
		{
			Sound->LoadLevelSounds(LevelDir); // level.snd_static
		}
		if (OnBuilt)
		{
			OnBuilt(*this);
		}
		return Summary;
	}, this);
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

UStaticMesh* ANoolithLevelActor::LoadLevelMesh(const FString& File, TArray<UMaterialInterface*>& OutSectionMaterials, FString& OutError)
{
	if (UStaticMesh* Imported = LoadImportedMesh(File, OutSectionMaterials))
	{
		return Imported;
	}
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	return Assets ? Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), OutError) : nullptr;
}

void ANoolithLevelActor::AddCell(const TSharedPtr<FJsonObject>& Cell)
{
	const FString File = Cell->GetStringField(TEXT("mesh"));
	FString Error;
	TArray<UMaterialInterface*> SectionMaterials;
	UStaticMesh* Mesh = LoadLevelMesh(File, SectionMaterials, Error);
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(this);
	Component->SetStaticMesh(Mesh);
	for (int32 i = 0; i < SectionMaterials.Num(); ++i)
	{
		Component->SetMaterial(i, SectionMaterials[i]);
	}
	Component->SetMobility(EComponentMobility::Static);
	Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Component->SetupAttachment(Root);
	Component->RegisterComponent();
	CellComponents.Add(Component);
	LevelBounds += Mesh->GetBoundingBox();
	Triangles += static_cast<int32>(Cell->GetNumberField(TEXT("triangles")));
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
	if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), Error))
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	// Bushes and grass are walk-through in the game: no collision for them.
	if (UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld()))
	{
		if (const noolith::GameMaterialLibrary* Materials = Surfaces->GetMaterials())
		{
			NoolithRemovePassableTriangles(Data, *Materials);
		}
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
	Component->bUseAsyncCooking = true;
	Component->SetupAttachment(Root);
	Component->RegisterComponent();
	Component->CreateMeshSection(0, Vertices, Triangles32, {}, {}, {}, {}, true);
	Component->SetMeshSectionVisible(0, false);
	Component->SetCollisionEnabled(ECollisionEnabled::QueryAndPhysics);
	Component->SetCollisionProfileName(UCollisionProfile::BlockAll_ProfileName);
	CollisionComponents.Add(Component);
	CollisionTriangles += Triangles32.Num() / 3;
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

TArray<ANoolithLevelActor::FPropGroup> ANoolithLevelActor::ReadSpawn()
{
	TArray<FPropGroup> Groups;
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.spawn"))))
	{
		return Groups;
	}
	const std::vector<noolith::SpawnObject> Objects = noolith::ReadLevelSpawn(noolith::Bytes(Bytes.GetData(), Bytes.GetData() + Bytes.Num()));
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString DataDir = Assets ? Assets->GetGameDataDir() : FString();

	// The entity's model is one of the strings in its state: the first that names a converted model.
	// Level-embedded models ("meshes\\brkbl#0.ogf") live under levels/<name>/meshes.
	TMap<FString, bool> Exists;
	auto FindModel = [&](const std::vector<std::string>& Strings) -> FString
	{
		for (const std::string& Raw : Strings)
		{
			FString S = FString(UTF8_TO_TCHAR(Raw.c_str())).ToLower().Replace(TEXT("\\"), TEXT("/"));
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

	TMap<FString, int32> GroupOf;
	for (const noolith::SpawnObject& O : Objects)
	{
		const FString Section = FString(UTF8_TO_TCHAR(O.section.c_str())).ToLower();
		const FVector Location(O.position[0], O.position[1], O.position[2]);
		const auto& M = O.transform;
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
		const FString Model = FindModel(O.strings);
		// People and monsters need skeletal animation, which isn't in yet: leave them out rather than
		// stand them in their bind pose.
		if (Model.IsEmpty() || Model.StartsWith(TEXT("meshes/actors/")) || Model.StartsWith(TEXT("meshes/monsters/")))
		{
			continue;
		}
		const FVector AxisX(M[0], M[1], M[2]), AxisY(M[3], M[4], M[5]), AxisZ(M[6], M[7], M[8]), Origin(M[9], M[10], M[11]);
		FMatrix Matrix = FMatrix::Identity;
		Matrix.SetAxes(&AxisX, &AxisY, &AxisZ, &Origin);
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

void ANoolithLevelActor::AddProps(const FPropGroup& Group)
{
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
	// Doors get none: they can't be opened yet, and a closed one would block the way.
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

void ANoolithLevelActor::AddParticles()
{
	TArray<uint8> Bytes;
	UWorld* World = GetWorld();
	if (!World || !FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.ps_static"))))
	{
		return;
	}
	for (const noolith::StaticParticle& P : noolith::ReadStaticParticles(noolith::Bytes(Bytes.GetData(), Bytes.GetData() + Bytes.Num())))
	{
		const auto& M = P.transform;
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
		if (Effect && Effect->Play(UTF8_TO_TCHAR(P.effect.c_str()), true))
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
	for (ANoolithParticles* Effect : Particles)
	{
		if (IsValid(Effect))
		{
			Effect->Destroy();
		}
	}
	Particles.Reset();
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
	Super::EndPlay(EndPlayReason);
}
