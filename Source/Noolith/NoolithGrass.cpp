#include "NoolithGrass.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithMeshLoader.h"
#include "NoolithSurfaces.h"
#include "NoolithText.h"

#include "NoolithGpu.h"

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
	TEXT("noolith.GrassShadows"), 1, TEXT("Let the grass near the camera cast shadows (the game's r2_sun_details); 0 = none."));

static TAutoConsoleVariable<float> CVarNoolithGrassShadowDistance(
	TEXT("noolith.GrassShadowDistance"), 25.0f,
	TEXT("How far from the camera grass casts shadows, in metres (the game draws grass into the sun's near cascade only)."));

namespace
{
	constexpr int32 BlockSlots = 8;      // slots per block side
	constexpr float SlotSize = 200.0f;   // cm
	constexpr float BlockSize = BlockSlots * SlotSize;
	constexpr double BuildBudgetSeconds = 0.004; // per frame
	constexpr int32 MaxGpuBlocks = 16;   // blocks per graphics card batch

	uint32 GrassFloatBits(float F)
	{
		uint32 U;
		FMemory::Memcpy(&U, &F, sizeof(U));
		return U;
	}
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
	bGpuFailed = false;

	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *FPaths::Combine(LevelDir, TEXT("level.details"))))
	{
		return false;
	}
	Details.reset(noolith_details_load(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}));
	if (!Details)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s/level.details: %s"), *LevelName, *NoolithToString(noolith_last_error()));
		return false;
	}
	int32 Range[4];
	if (!noolith_details_slot_range(Details.get(), Range))
	{
		return false;
	}
	MinSlot = FIntPoint(Range[0], Range[1]);
	MaxSlot = FIntPoint(Range[2], Range[3]);

	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	const FString DataDir = Assets ? Assets->GetGameDataDir() : FString();
	const size_t ObjectCount = noolith_details_object_count(Details.get());
	for (size_t i = 0; i < ObjectCount; ++i)
	{
		NoolithDetailObject Object;
		if (!noolith_details_object(Details.get(), i, &Object))
		{
			Meshes.Add(nullptr);
			continue;
		}
		// The detail texture is usually the level's own (levels/<name>/build_details).
		FString Texture = NoolithToString(Object.texture).ToLower().Replace(TEXT("\\"), TEXT("/"));
		const FString LevelTexture = FString::Printf(TEXT("levels/%s/%s"), *LevelName, *Texture);
		const FString TextureKey = IFileManager::Get().FileExists(*FPaths::Combine(DataDir, LevelTexture + TEXT(".ntex")))
			? LevelTexture : TEXT("textures/") + Texture;

		const uint32 Flags = Object.flags; // the object's text goes with the nmesh's call
		const FNoolithUtf8 TextureKeyText(TextureKey);
		const NoolithStr Nmesh = noolith_details_object_nmesh(Details.get(), i, TextureKeyText.Str());
		FNoolithMeshData Data;
		FString Error;
		UStaticMesh* Mesh = nullptr;
		if (Data.Parse(reinterpret_cast<const uint8*>(Nmesh.data), static_cast<int64>(Nmesh.size), Error) && Data.Indices.Num() > 0)
		{
			UMaterialInterface* Material = MakeMaterial(TextureKey, (Flags & 1u) == 0);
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
	TArray<TArray<FTransform>> PerObject;
	PerObject.SetNum(Meshes.Num());
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	if (!Details || !Surfaces)
	{
		AddBlock(Block, PerObject);
		return;
	}
	const float Density = FMath::Clamp(CVarNoolithGrassDensity.GetValueOnGameThread(), 0.1f, 2.0f);
	// X-Ray drops each instance on the highest static surface in the slot that isn't passable.
	const NoolithDetailGround Ground = [](void* User, float X, float Y, float Top, float Bottom, float* OutZ) -> bool
	{
		FNoolithSurfaceHit Hit;
		if (!static_cast<UNoolithSurfaceSubsystem*>(User)->FindSurface(FVector(X, Y, Top), 0.0f, Top - Bottom, Hit, ENoolithSurfaceSkip::Passable) ||
			Hit.bLiquid)
		{
			return false;
		}
		*OutZ = Hit.GroundZ;
		return true;
	};
	const NoolithEachDetailInstance Place = [](void* User, const NoolithDetailInstance* I)
	{
		TArray<TArray<FTransform>>& Out = *static_cast<TArray<TArray<FTransform>>*>(User);
		if (Out.IsValidIndex(static_cast<int32>(I->object)))
		{
			Out[static_cast<int32>(I->object)].Add(FTransform(FRotator(0.0f, FMath::RadiansToDegrees(I->yaw), 0.0f),
				FVector(I->position[0], I->position[1], I->position[2]), FVector(I->scale)));
		}
	};

	for (int32 SY = 0; SY < BlockSlots; ++SY)
	{
		for (int32 SX = 0; SX < BlockSlots; ++SX)
		{
			const int32 X = Block.X * BlockSlots + SX, Y = Block.Y * BlockSlots + SY;
			if (noolith_details_slot_empty(Details.get(), X, Y))
			{
				continue;
			}
			noolith_details_generate_slot(Details.get(), X, Y, Density, 1.0f, Ground, Surfaces, Place, &PerObject);
		}
	}
	AddBlock(Block, PerObject);
}

bool UNoolithGrassComponent::StartGpuBatch(const TArray<TPair<float, FIntPoint>>& Wanted)
{
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	if (!Details || !Surfaces)
	{
		return false;
	}
	const float Density = FMath::Clamp(CVarNoolithGrassDensity.GetValueOnGameThread(), 0.1f, 2.0f);
	FNoolithGrassJob Job;
	Job.DSize = static_cast<uint32>(FMath::CeilToInt(2.0f / Density));
	Job.Jitter = Density / 1.7f;
	Job.HeightScale = 1.0f;
	Job.Dither.Append(noolith_details_dither(Details.get()), 256);
	const size_t ObjectCount = noolith_details_object_count(Details.get());
	for (size_t i = 0; i < ObjectCount; ++i)
	{
		NoolithDetailObject Object;
		const bool bObject = noolith_details_object(Details.get(), i, &Object);
		Job.Scales.Add(bObject ? FVector2f(Object.min_scale, Object.max_scale) : FVector2f(1.0f, 1.0f));
	}
	const float Margin = Job.Jitter * 100.0f + 1.0f; // instances can be jittered out of their slot

	TArray<FGpuBlock> Batch;
	const double Start = FPlatformTime::Seconds();
	for (const TPair<float, FIntPoint>& W : Wanted)
	{
		if (Batch.Num() >= MaxGpuBlocks || FPlatformTime::Seconds() - Start > BuildBudgetSeconds)
		{
			break;
		}
		FGpuBlock& Entry = Batch.AddDefaulted_GetRef();
		Entry.Block = W.Value;
		Entry.FirstSlot = Job.Slots.Num() / 6;
		for (int32 SY = 0; SY < BlockSlots; ++SY)
		{
			for (int32 SX = 0; SX < BlockSlots; ++SX)
			{
				const int32 X = W.Value.X * BlockSlots + SX, Y = W.Value.Y * BlockSlots + SY;
				NoolithDetailSlot S;
				if (noolith_details_slot_empty(Details.get(), X, Y) || !noolith_details_slot(Details.get(), X, Y, &S))
				{
					continue;
				}
				// The slot's ground, in Unreal cm: X along X-Ray z, Y along X-Ray x.
				const float MinX = S.xr_z * SlotSize - Margin, MaxX = (S.xr_z + 1) * SlotSize + Margin;
				const float MinY = S.xr_x * SlotSize - Margin, MaxY = (S.xr_x + 1) * SlotSize + Margin;
				const float Bottom = (S.y_base - 0.05f) * 100.0f, Top = (S.y_base + S.y_height) * 100.0f;
				const uint32 FirstTriangle = static_cast<uint32>(Job.Triangles.Num() / 3);
				const int32 Count = Surfaces->GatherTriangles(MinX, MinY, MaxX, MaxY, Bottom, Top, Job.Triangles);
				const uint32 Ids = uint32(S.id[0]) | (uint32(S.id[1]) << 8) | (uint32(S.id[2]) << 16) | (uint32(S.id[3]) << 24);
				const uint32 Seed = static_cast<uint32>(0x12071980 ^ (S.xr_x * S.xr_z));
				Job.Slots.Add(FUintVector4(GrassFloatBits(S.xr_x * 2.0f), GrassFloatBits(S.xr_z * 2.0f), GrassFloatBits(S.y_base), GrassFloatBits(S.y_height)));
				Job.Slots.Add(FUintVector4(Ids, FirstTriangle, static_cast<uint32>(Count), Seed));
				for (int32 P = 0; P < 4; ++P)
				{
					Job.Slots.Add(FUintVector4(GrassFloatBits(S.alpha[P][0]), GrassFloatBits(S.alpha[P][1]), GrassFloatBits(S.alpha[P][2]), GrassFloatBits(S.alpha[P][3])));
				}
				++Entry.NumSlots;
			}
		}
	}

	// Blocks with no grass at all are done already.
	TArray<TArray<FTransform>> Nothing;
	Nothing.SetNum(Meshes.Num());
	for (int32 i = Batch.Num() - 1; i >= 0; --i)
	{
		if (Batch[i].NumSlots == 0)
		{
			AddBlock(Batch[i].Block, Nothing);
			Batch.RemoveAt(i);
		}
	}
	if (Batch.Num() == 0)
	{
		return true;
	}
	GpuRequest = NoolithGpuPlaceGrass(MoveTemp(Job));
	if (!GpuRequest)
	{
		return false;
	}
	GpuBlocks = MoveTemp(Batch);
	for (const FGpuBlock& Entry : GpuBlocks)
	{
		Pending.Add(Entry.Block);
	}
	return true;
}

void UNoolithGrassComponent::FinishGpuBatch()
{
	TSharedPtr<FNoolithGrassRequest, ESPMode::ThreadSafe> Request = MoveTemp(GpuRequest);
	TArray<FGpuBlock> Batch = MoveTemp(GpuBlocks);
	GpuRequest.Reset();
	GpuBlocks.Reset();
	for (const FGpuBlock& Entry : Batch)
	{
		Pending.Remove(Entry.Block);
	}
	if (!Request || !Request->Succeeded())
	{
		bGpuFailed = true; // the blocks are built on the CPU from the next frame
		return;
	}
	for (const FGpuBlock& Entry : Batch)
	{
		TArray<TArray<FTransform>> PerObject;
		PerObject.SetNum(Meshes.Num());
		for (int32 S = Entry.FirstSlot; S < Entry.FirstSlot + Entry.NumSlots && S < Request->Instances.Num(); ++S)
		{
			for (const FNoolithGrassInstance& I : Request->Instances[S])
			{
				if (PerObject.IsValidIndex(static_cast<int32>(I.Object)))
				{
					PerObject[static_cast<int32>(I.Object)].Add(FTransform(FRotator(0.0f, FMath::RadiansToDegrees(I.Yaw), 0.0f),
						FVector(I.Position), FVector(I.Scale)));
				}
			}
		}
		AddBlock(Entry.Block, PerObject);
	}
}

void UNoolithGrassComponent::AddBlock(const FIntPoint& Block, const TArray<TArray<FTransform>>& PerObject)
{
	FBlock& Out = Blocks.Add(Block);
	const bool bShadows = false; // blocks start without shadows; UpdateShadows turns on the near ones
	const float Distance = CVarNoolithGrassDistance.GetValueOnGameThread() * 100.0f;
	for (int32 i = 0; i < PerObject.Num() && i < Meshes.Num(); ++i)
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

void UNoolithGrassComponent::UpdateShadows(const FVector& Camera)
{
	// Grass casts shadows only near the camera, as X-Ray draws it into the sun's near cascade only
	// (r2_sun_details): shadows from every blade out to the draw distance cost far more than they
	// show. A block switches on inside the distance and off a quarter of a block beyond it, so it
	// doesn't flip back and forth at the edge.
	const bool bEnabled = CVarNoolithGrassShadows.GetValueOnGameThread() != 0;
	const float Near = FMath::Clamp(CVarNoolithGrassShadowDistance.GetValueOnGameThread(), 0.0f, 300.0f) * 100.0f;
	for (TPair<FIntPoint, FBlock>& Pair : Blocks)
	{
		FBlock& Block = Pair.Value;
		// Distance from the camera to the nearest point of the block.
		const FVector2D Min(Pair.Key.X * BlockSize, Pair.Key.Y * BlockSize);
		const FVector2D Closest(FMath::Clamp<double>(Camera.X, Min.X, Min.X + BlockSize), FMath::Clamp<double>(Camera.Y, Min.Y, Min.Y + BlockSize));
		const float D = static_cast<float>(FVector2D::Distance(Closest, FVector2D(Camera)));
		const bool bWant = bEnabled && D <= (Block.bShadows ? Near + BlockSize * 0.25f : Near);
		if (bWant == Block.bShadows)
		{
			continue;
		}
		Block.bShadows = bWant;
		for (UInstancedStaticMeshComponent* Component : Block.Components)
		{
			if (Component)
			{
				Component->SetCastShadow(bWant);
			}
		}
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
	GpuRequest.Reset(); // results for the old settings are thrown away
	GpuBlocks.Reset();
	Pending.Reset();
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
	if (!bEnabled || Density != AppliedDensity)
	{
		ClearBlocks(); // settings changed: rebuild
		AppliedDensity = Density;
		if (!bEnabled)
		{
			return;
		}
	}

	const FVector Camera = PC->PlayerCameraManager->GetCameraLocation();
	UpdateShadows(Camera);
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
			if (Blocks.Contains(Key) || Pending.Contains(Key))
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

	// On the graphics card: one batch at a time; the results take a frame or two to come back.
	if (!bGpuFailed && NoolithGpuGrassAvailable())
	{
		if (GpuRequest)
		{
			NoolithGpuPollGrass(GpuRequest);
			if (GpuRequest->IsDone())
			{
				FinishGpuBatch();
			}
			return;
		}
		if (Wanted.Num() == 0 || StartGpuBatch(Wanted))
		{
			return;
		}
		bGpuFailed = true;
	}
	else if (GpuRequest)
	{
		// Switched to the CPU mid-batch: those blocks are built here instead.
		GpuRequest.Reset();
		GpuBlocks.Reset();
		Pending.Reset();
	}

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
