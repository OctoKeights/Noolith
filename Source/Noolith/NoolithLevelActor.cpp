#include "NoolithLevelActor.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"
#include "NoolithProgress.h"

#include "Components/DirectionalLightComponent.h"
#include "Components/HierarchicalInstancedStaticMeshComponent.h"
#include "Components/PointLightComponent.h"
#include "Components/StaticMeshComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/CollisionProfile.h"
#include "Engine/StaticMesh.h"
#include "HAL/IConsoleManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

static TAutoConsoleVariable<int32> CVarNoolithLevelLights(
	TEXT("noolith.LevelLights"),
	1,
	TEXT("Spawn the converted level's static lights (0 = off, 1 = on). Applies to levels loaded afterwards."));

static TAutoConsoleVariable<int32> CVarNoolithLevelCollision(
	TEXT("noolith.LevelCollision"),
	1,
	TEXT("Build collision from level.cform (0 = off, 1 = on). Applies to levels loaded afterwards."));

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

	bBuilding = true;
	FNoolithProgress::RunOnGameThread(TEXT("Loading ") + LevelName, MoveTemp(Work), [this, OnBuilt]() -> FString
	{
		bBuilding = false;
		const FString Summary = FString::Printf(
			TEXT("%d cells (%d triangles), %d tree types (%d instances), %d collision triangles, %d lights, %d failed"),
			CellComponents.Num(), Triangles, TreeComponents.Num(), TreeInstances, CollisionTriangles, Lights, Failed);
		if (CellComponents.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Level %s has no geometry."), *LevelName);
		}
		if (OnBuilt)
		{
			OnBuilt(*this);
		}
		return Summary;
	}, this);
	return true;
}

void ANoolithLevelActor::AddCell(const TSharedPtr<FJsonObject>& Cell)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString File = Cell->GetStringField(TEXT("mesh"));
	FString Error;
	UStaticMesh* Mesh = Assets ? Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), Error) : nullptr;
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(this);
	Component->SetStaticMesh(Mesh);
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
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString File = Tree->GetStringField(TEXT("mesh"));
	FString Error;
	UStaticMesh* Mesh = Assets ? Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), Error) : nullptr;
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
		return;
	}
	UHierarchicalInstancedStaticMeshComponent* Component = NewObject<UHierarchicalInstancedStaticMeshComponent>(this);
	Component->SetStaticMesh(Mesh);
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
	// Hidden procedural mesh with complex collision, cooked at runtime.
	FNoolithMeshData Data;
	FString Error;
	if (!Data.LoadFromFile(FPaths::Combine(LevelDir, File), Error))
	{
		UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
		++Failed;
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
	for (const TSharedPtr<FJsonValue>& LightValue : LightValues)
	{
		const TSharedPtr<FJsonObject> Light = LightValue->AsObject();
		const int32 Type = static_cast<int32>(Light->GetNumberField(TEXT("type")));
		const FVector Color = ReadVector(Light->GetArrayField(TEXT("color")));
		const FLinearColor LinearColor(static_cast<float>(FMath::Max(0.0, Color.X)), static_cast<float>(FMath::Max(0.0, Color.Y)), static_cast<float>(FMath::Max(0.0, Color.Z)));
		const float Brightness = FMath::Max3(LinearColor.R, LinearColor.G, LinearColor.B);
		if (Brightness <= KINDA_SMALL_NUMBER)
		{
			continue;
		}
		if (Type == 3)
		{
			// X-Ray's sun direction; outdoor levels get their sun from the weather system later.
			UDirectionalLightComponent* Sun = NewObject<UDirectionalLightComponent>(this);
			Sun->SetupAttachment(Root);
			Sun->SetWorldRotation(ReadVector(Light->GetArrayField(TEXT("direction"))).Rotation());
			Sun->SetLightColor(LinearColor / Brightness);
			Sun->RegisterComponent();
		}
		else
		{
			UPointLightComponent* Point = NewObject<UPointLightComponent>(this);
			Point->SetupAttachment(Root);
			Point->SetWorldLocation(ReadVector(Light->GetArrayField(TEXT("position"))));
			Point->SetAttenuationRadius(static_cast<float>(FMath::Max(100.0, Light->GetNumberField(TEXT("range")))));
			Point->SetLightColor(LinearColor / Brightness);
			Point->SetIntensity(Brightness * 2000.0f);
			Point->SetCastShadows(false);
			Point->RegisterComponent();
		}
		++Lights;
	}
}
