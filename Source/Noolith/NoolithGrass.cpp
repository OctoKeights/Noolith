#include "NoolithGrass.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"
#include "NoolithSurfaces.h"

#include "NoolithData/Details.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/InstancedStaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/FileManager.h"
#include "HAL/IConsoleManager.h"
#include "HAL/PlatformTime.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

static TAutoConsoleVariable<int32> CVarNoolithGrass(
	TEXT("noolith.Grass"), 1, TEXT("Show the levels' grass and other detail objects (level.details)."));

static TAutoConsoleVariable<float> CVarNoolithGrassDistance(
	TEXT("noolith.GrassDistance"), 60.0f, TEXT("How far grass is drawn, in metres (the game draws it to about 50-75 m)."));

static TAutoConsoleVariable<float> CVarNoolithGrassDensity(
	TEXT("noolith.GrassDensity"), 0.3f,
	TEXT("Grass spacing in metres, as the game's r__detail_density (0.2 dense .. 0.6 sparse; default 0.3)."));

static TAutoConsoleVariable<int32> CVarNoolithGrassShadows(
	TEXT("noolith.GrassShadows"), 0, TEXT("Let grass cast shadows (costly; the game doesn't)."));

namespace
{
	constexpr int32 BlockSlots = 8;      // slots per block side
	constexpr float SlotSize = 200.0f;   // cm
	constexpr float BlockSize = BlockSlots * SlotSize;
	constexpr double BuildBudgetSeconds = 0.004; // per frame
}

UNoolithGrassComponent::UNoolithGrassComponent()
{
	PrimaryComponentTick.bCanEverTick = true;
	PrimaryComponentTick.bStartWithTickEnabled = true;
	bAutoActivate = true;
	SetMobility(EComponentMobility::Static);
}

UMaterialInterface* UNoolithGrassComponent::MakeMaterial(const FString& TextureKey, bool bSway)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	if (!Assets)
	{
		return nullptr;
	}
	// M_NoolithGrass (noolith.CreateBaseMaterials) sways in the wind; without it, the masked base material.
	static const TCHAR* GrassPath = TEXT("/Game/Noolith/Materials/M_NoolithGrass.M_NoolithGrass");
	if (UMaterialInterface* Grass = LoadObject<UMaterialInterface>(nullptr, GrassPath, nullptr, LOAD_NoWarn | LOAD_Quiet))
	{
		UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Grass, this);
		if (UTexture* Texture = Assets->LoadTexture(TextureKey))
		{
			Instance->SetTextureParameterValue(TEXT("Base"), Texture);
		}
		Instance->SetScalarParameterValue(TEXT("Sway"), bSway ? 1.0f : 0.0f);
		return Instance;
	}
	FNoolithMeshMaterial Material;
	Material.Shader = TEXT("details\\blend");
	Material.Textures = TextureKey;
	Material.Blend = 1;
	Material.Flags = 1;
	return Assets->GetMaterial(Material);
}

bool UNoolithGrassComponent::Setup(const FString& LevelDir, const FString& LevelName)
{
	ClearBlocks();
	Meshes.Reset();
	Details.reset();

	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.details"))))
	{
		return false;
	}
	try
	{
		auto Data = std::make_shared<noolith::DetailData>();
		Data->Load(noolith::Bytes(Bytes.GetData(), Bytes.GetData() + Bytes.Num()));
		Details = Data;
	}
	catch (const std::exception& E)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s/level.details: %s"), *LevelName, UTF8_TO_TCHAR(E.what()));
		return false;
	}
	if (!Details->SlotRange(MinSlot.X, MinSlot.Y, MaxSlot.X, MaxSlot.Y))
	{
		return false;
	}

	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString DataDir = Assets ? Assets->GetGameDataDir() : FString();
	for (size_t i = 0; i < Details->Objects().size(); ++i)
	{
		const noolith::DetailObject& Object = Details->Objects()[i];
		// The detail texture is usually the level's own (levels/<name>/build_details).
		FString Texture = FString(UTF8_TO_TCHAR(Object.texture.c_str())).ToLower().Replace(TEXT("\\"), TEXT("/"));
		const FString LevelTexture = FString::Printf(TEXT("levels/%s/%s"), *LevelName, *Texture);
		const FString TextureKey = IFileManager::Get().FileExists(*FPaths::Combine(DataDir, LevelTexture + TEXT(".ntex")))
			? LevelTexture : TEXT("textures/") + Texture;

		const noolith::Bytes Nmesh = Details->ObjectNmesh(i, TCHAR_TO_UTF8(*TextureKey));
		FNoolithMeshData Data;
		FString Error;
		UStaticMesh* Mesh = nullptr;
		if (Data.Parse(Nmesh.data(), static_cast<int64>(Nmesh.size()), Error) && Data.Indices.Num() > 0)
		{
			UMaterialInterface* Material = MakeMaterial(TextureKey, (Object.flags & 1u) == 0);
			Mesh = FNoolithMeshLoader::BuildStaticMesh(Data, {Material}, FString::Printf(TEXT("Detail_%s_%d"), *LevelName, static_cast<int32>(i)), this, Error);
		}
		if (!Mesh)
		{
			UE_LOG(LogNoolith, Verbose, TEXT("Noolith: detail object %d: %s"), static_cast<int32>(i), *Error);
		}
		Meshes.Add(Mesh);
	}
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d detail objects, slots %d..%d x %d..%d"),
		Meshes.Num(), MinSlot.X, MaxSlot.X, MinSlot.Y, MaxSlot.Y);
	return true;
}

void UNoolithGrassComponent::BuildBlock(const FIntPoint& Block)
{
	FBlock& Out = Blocks.Add(Block);
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	if (!Details || !Surfaces)
	{
		return;
	}
	const float Density = FMath::Clamp(CVarNoolithGrassDensity.GetValueOnGameThread(), 0.1f, 2.0f);
	const noolith::DetailData::GroundFn Ground = [Surfaces](float X, float Y, float Top, float Bottom, float& OutZ)
	{
		// X-Ray drops each instance on the highest static surface in the slot that isn't passable.
		FNoolithSurfaceHit Hit;
		if (!Surfaces->FindSurface(FVector(X, Y, Top), 0.0f, Top - Bottom, Hit, ENoolithSurfaceSkip::Passable) || Hit.bLiquid)
		{
			return false;
		}
		OutZ = Hit.GroundZ;
		return true;
	};

	TArray<TArray<FTransform>> PerObject;
	PerObject.SetNum(Meshes.Num());
	std::vector<noolith::DetailInstance> Instances;
	for (int32 SY = 0; SY < BlockSlots; ++SY)
	{
		for (int32 SX = 0; SX < BlockSlots; ++SX)
		{
			const int32 X = Block.X * BlockSlots + SX, Y = Block.Y * BlockSlots + SY;
			if (Details->SlotEmpty(X, Y))
			{
				continue;
			}
			Instances.clear();
			Details->GenerateSlot(X, Y, Density, 1.0f, Ground, Instances);
			for (const noolith::DetailInstance& I : Instances)
			{
				if (PerObject.IsValidIndex(I.object))
				{
					PerObject[I.object].Add(FTransform(FRotator(0.0f, FMath::RadiansToDegrees(I.yaw), 0.0f),
						FVector(I.position[0], I.position[1], I.position[2]), FVector(I.scale)));
				}
			}
		}
	}

	const bool bShadows = CVarNoolithGrassShadows.GetValueOnGameThread() != 0;
	const float Distance = CVarNoolithGrassDistance.GetValueOnGameThread() * 100.0f;
	for (int32 i = 0; i < PerObject.Num(); ++i)
	{
		if (PerObject[i].Num() == 0 || !Meshes[i])
		{
			continue;
		}
		UInstancedStaticMeshComponent* Component = NewObject<UInstancedStaticMeshComponent>(GetOwner());
		Component->SetStaticMesh(Meshes[i]);
		Component->SetMobility(EComponentMobility::Static);
		Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Component->SetCastShadow(bShadows);
		Component->bAffectDistanceFieldLighting = false;
		Component->SetCullDistances(static_cast<int32>(Distance * 0.9f), static_cast<int32>(Distance + BlockSize));
		Component->SetupAttachment(this);
		Component->RegisterComponent();
		Component->AddInstances(PerObject[i], false, true);
		Out.Components.Add(Component);
		AllComponents.Add(Component);
		Out.Instances += PerObject[i].Num();
	}
}

void UNoolithGrassComponent::DropBlock(const FIntPoint& Block)
{
	if (FBlock* Found = Blocks.Find(Block))
	{
		for (UInstancedStaticMeshComponent* Component : Found->Components)
		{
			if (Component)
			{
				AllComponents.Remove(Component);
				Component->DestroyComponent();
			}
		}
		Blocks.Remove(Block);
	}
}

void UNoolithGrassComponent::ClearBlocks()
{
	TArray<FIntPoint> Keys;
	Blocks.GetKeys(Keys);
	for (const FIntPoint& Key : Keys)
	{
		DropBlock(Key);
	}
}

void UNoolithGrassComponent::OnUnregister()
{
	ClearBlocks();
	Super::OnUnregister();
}

void UNoolithGrassComponent::TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction)
{
	Super::TickComponent(DeltaTime, TickType, ThisTickFunction);
	UWorld* World = GetWorld();
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!Details || !PC || !PC->PlayerCameraManager)
	{
		return;
	}
	const bool bEnabled = CVarNoolithGrass.GetValueOnGameThread() != 0;
	const float Density = CVarNoolithGrassDensity.GetValueOnGameThread();
	const bool bShadows = CVarNoolithGrassShadows.GetValueOnGameThread() != 0;
	if (!bEnabled || Density != AppliedDensity || bShadows != bAppliedShadows)
	{
		ClearBlocks(); // settings changed: rebuild
		AppliedDensity = Density;
		bAppliedShadows = bShadows;
		if (!bEnabled)
		{
			return;
		}
	}

	const FVector Camera = PC->PlayerCameraManager->GetCameraLocation();
	const float Radius = FMath::Clamp(CVarNoolithGrassDistance.GetValueOnGameThread(), 10.0f, 300.0f) * 100.0f;
	const FIntPoint MinBlock(FMath::FloorToInt(MinSlot.X / float(BlockSlots)), FMath::FloorToInt(MinSlot.Y / float(BlockSlots)));
	const FIntPoint MaxBlock(FMath::FloorToInt(MaxSlot.X / float(BlockSlots)), FMath::FloorToInt(MaxSlot.Y / float(BlockSlots)));

	// Drop blocks that are out of range (with some slack so they don't flicker at the edge).
	TArray<FIntPoint> Far;
	for (const TPair<FIntPoint, FBlock>& Pair : Blocks)
	{
		const FVector2D Centre((Pair.Key.X + 0.5) * BlockSize, (Pair.Key.Y + 0.5) * BlockSize);
		if (FVector2D::Distance(Centre, FVector2D(Camera)) > Radius + BlockSize * 1.5f)
		{
			Far.Add(Pair.Key);
		}
	}
	for (const FIntPoint& Key : Far)
	{
		DropBlock(Key);
	}

	// Build the missing blocks in range, nearest first, within a small time budget per frame.
	const int32 CX = FMath::FloorToInt(Camera.X / BlockSize), CY = FMath::FloorToInt(Camera.Y / BlockSize);
	const int32 Reach = FMath::CeilToInt(Radius / BlockSize) + 1;
	TArray<TPair<float, FIntPoint>> Wanted;
	for (int32 Y = FMath::Max(CY - Reach, MinBlock.Y); Y <= FMath::Min(CY + Reach, MaxBlock.Y); ++Y)
	{
		for (int32 X = FMath::Max(CX - Reach, MinBlock.X); X <= FMath::Min(CX + Reach, MaxBlock.X); ++X)
		{
			const FIntPoint Key(X, Y);
			if (Blocks.Contains(Key))
			{
				continue;
			}
			const FVector2D Centre((X + 0.5) * BlockSize, (Y + 0.5) * BlockSize);
			const float D = static_cast<float>(FVector2D::Distance(Centre, FVector2D(Camera)));
			if (D <= Radius + BlockSize * 0.75f)
			{
				Wanted.Add({D, Key});
			}
		}
	}
	Wanted.Sort([](const TPair<float, FIntPoint>& A, const TPair<float, FIntPoint>& B) { return A.Key < B.Key; });
	const double Start = FPlatformTime::Seconds();
	for (const TPair<float, FIntPoint>& W : Wanted)
	{
		BuildBlock(W.Value);
		if (FPlatformTime::Seconds() - Start > BuildBudgetSeconds)
		{
			break;
		}
	}
}
