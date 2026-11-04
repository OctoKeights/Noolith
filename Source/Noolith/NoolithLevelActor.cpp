#include "NoolithLevelActor.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"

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

bool ANoolithLevelActor::BuildLevel(const FString& InLevelName, FString& OutError)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Assets)
	{
		OutError = TEXT("no Noolith asset subsystem (is a game running?)");
		return false;
	}

	LevelName = InLevelName.ToLower();
	const FString Dir = FPaths::Combine(Assets->GetGameDataDir(), TEXT("levels"), LevelName);
	FString JsonText;
	if (!FFileHelper::LoadFileToString(JsonText, *FPaths::Combine(Dir, TEXT("level.json"))))
	{
		OutError = FString::Printf(TEXT("%s/level.json not found; run NoolithConverter convert first"), *Dir);
		return false;
	}
	TSharedPtr<FJsonObject> Json;
	if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(JsonText), Json) || !Json.IsValid())
	{
		OutError = TEXT("level.json is not valid JSON");
		return false;
	}

	const double Start = FPlatformTime::Seconds();
	int32 Triangles = 0, Failed = 0;

	// Static geometry
	for (const TSharedPtr<FJsonValue>& CellValue : Json->GetArrayField(TEXT("cells")))
	{
		const TSharedPtr<FJsonObject> Cell = CellValue->AsObject();
		const FString File = Cell->GetStringField(TEXT("mesh"));
		FString Error;
		UStaticMesh* Mesh = Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), Error);
		if (!Mesh)
		{
			UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
			++Failed;
			continue;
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

	// Trees: one instanced component per tree type
	int32 TreeInstances = 0;
	for (const TSharedPtr<FJsonValue>& TreeValue : Json->GetArrayField(TEXT("trees")))
	{
		const TSharedPtr<FJsonObject> Tree = TreeValue->AsObject();
		const FString File = Tree->GetStringField(TEXT("mesh"));
		FString Error;
		UStaticMesh* Mesh = Assets->LoadMesh(FPaths::Combine(TEXT("levels"), LevelName, File), Error);
		if (!Mesh)
		{
			UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
			++Failed;
			continue;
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

	// Collision: hidden procedural meshes with complex collision (cooked at runtime)
	int32 CollisionTriangles = 0;
	if (CVarNoolithLevelCollision.GetValueOnGameThread() != 0)
	{
		for (const TSharedPtr<FJsonValue>& CollisionValue : Json->GetArrayField(TEXT("collision")))
		{
			const FString File = CollisionValue->AsString();
			FNoolithMeshData Data;
			FString Error;
			if (!Data.LoadFromFile(FPaths::Combine(Dir, File), Error))
			{
				UE_LOG(LogNoolith, Warning, TEXT("%s: %s"), *File, *Error);
				++Failed;
				continue;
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
	}

	// Static lights
	int32 Lights = 0;
	if (CVarNoolithLevelLights.GetValueOnGameThread() != 0)
	{
		for (const TSharedPtr<FJsonValue>& LightValue : Json->GetArrayField(TEXT("lights")))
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

	UE_LOG(LogNoolith, Display,
		TEXT("Level %s: %d cells (%d triangles), %d tree types (%d instances), %d collision triangles, %d lights, %d failed, %.1f s"),
		*LevelName, CellComponents.Num(), Triangles, TreeComponents.Num(), TreeInstances, CollisionTriangles, Lights, Failed,
		FPlatformTime::Seconds() - Start);
	return CellComponents.Num() > 0;
}
