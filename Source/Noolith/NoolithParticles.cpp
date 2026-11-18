#include "NoolithParticles.h"
#include "NoolithLog.h"
#include "NoolithAssetSubsystem.h"
#include "NoolithGpu.h"
#include "NoolithMeshLoader.h"
#include "NoolithSurfaces.h"
#include "NoolithText.h"

#include "Camera/PlayerCameraManager.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "Engine/TextureRenderTarget2D.h"
#include "Engine/World.h"
#include "GameFramework/PlayerController.h"
#include "HAL/IConsoleManager.h"
#include "Materials/MaterialInstanceDynamic.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"

static TAutoConsoleVariable<int32> CVarNoolithParticles(
	TEXT("noolith.Particles"), 1, TEXT("Show the games' particle effects (0 = hide)."));

static TAutoConsoleVariable<float> CVarNoolithParticleDistance(
	TEXT("noolith.ParticleDistance"), 150.0f, TEXT("Particle effects further than this from the camera (metres) pause."));

namespace
{
	FString GParticleLibraryFile;
	std::shared_ptr<NoolithParticleLibrary> GParticleLibrary;

	constexpr float RegionHalfSize = 2000.0f; // cm: the level's triangles 20 m around an effect that collides
	constexpr float RegionRefresh = 1000.0f;  // gathered again when it moves this far

	/** Unreal (cm; X forward, Y right, Z up) -> X-Ray (m; x right, y up, z forward) */
	void ParticleToXray(const FVector& V, float Scale, float* Out)
	{
		Out[0] = static_cast<float>(V.Y) * Scale;
		Out[1] = static_cast<float>(V.Z) * Scale;
		Out[2] = static_cast<float>(V.X) * Scale;
	}

	FVector ParticleFromXray(const float P[3], float Scale) { return FVector(P[2], P[0], P[1]) * Scale; }

	const float ParticleStill[3] = {0.0f, 0.0f, 0.0f}; // no velocity
}

// ---- Subsystem ----------------------------------------------------------------------------------

UNoolithParticleSubsystem* UNoolithParticleSubsystem::Get(const UObject* WorldContext)
{
	UWorld* World = WorldContext ? WorldContext->GetWorld() : nullptr;
	return World ? World->GetSubsystem<UNoolithParticleSubsystem>() : nullptr;
}

void UNoolithParticleSubsystem::Deinitialize()
{
	Gpu.Reset();
	Bookkeeping.reset();
	Library.reset();
	DataTexture = nullptr;
	QuadMeshes.Reset();
	Super::Deinitialize();
}

TStatId UNoolithParticleSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithParticleSubsystem, STATGROUP_Tickables);
}

std::shared_ptr<NoolithParticleLibrary> UNoolithParticleSubsystem::GetLibrary()
{
	return ANoolithParticles::GetLibrary(this);
}

NoolithGpuParticles* UNoolithParticleSubsystem::GetGpu(bool bForNewEffect)
{
	const UWorld* World = GetWorld();
	if (!Bookkeeping && (!World || !World->IsGameWorld() || !NoolithGpuParticlesAvailable()))
	{
		return nullptr;
	}
	if (bForNewEffect && !NoolithGpuParticlesAvailable())
	{
		return nullptr;
	}
	const bool bNew = !Bookkeeping;
	if (bNew)
	{
		Bookkeeping.reset(noolith_gpu_particles_new());
		Gpu = MakeShared<FNoolithGpuParticles>();
	}
	if (bNew || bForNewEffect)
	{
		// Only a new effect can need another game's library: the running ones don't look it up each frame.
		Library = GetLibrary();
		noolith_gpu_particles_set_library(Bookkeeping.get(), Library.get());
	}
	return Bookkeeping.get();
}

bool UNoolithParticleSubsystem::IsGpuPlayerPlaying(uint32 Player) const
{
	return Bookkeeping && Gpu && Gpu->IsPlaying(Player, noolith_gpu_particles_created_frame(Bookkeeping.get(), Player));
}

void UNoolithParticleSubsystem::EnsureDataTexture()
{
	const uint32 Texels = FMath::Max(1u, noolith_gpu_particles_slot_count(Bookkeeping.get())) * NOOLITH_GPU_RENDER_TEXELS;
	const uint32 Rows = FMath::RoundUpToPowerOfTwo(FMath::Max(64u, FMath::DivideAndRoundUp(Texels, NOOLITH_GPU_RENDER_WIDTH)));
	if (DataTexture && static_cast<uint32>(DataTexture->SizeY) >= Rows)
	{
		return;
	}
	bForceRender = DataTexture != nullptr; // a bigger one: every sprite again
	// A unique name: the old target is still in use until every sprite material has the new one.
	UTextureRenderTarget2D* Texture = NewObject<UTextureRenderTarget2D>(this,
		MakeUniqueObjectName(this, UTextureRenderTarget2D::StaticClass(), FName(TEXT("NoolithParticleData"))));
	Texture->RenderTargetFormat = RTF_RGBA32f;
	Texture->bCanCreateUAV = true;
	Texture->bAutoGenerateMips = false;
	Texture->Filter = TF_Nearest;
	Texture->ClearColor = FLinearColor(0.0f, 0.0f, 0.0f, -1.0f); // every sprite hidden to start with
	Texture->InitCustomFormat(NOOLITH_GPU_RENDER_WIDTH, Rows, PF_A32B32G32R32F, true);
	Texture->UpdateResourceImmediate(true);
	DataTexture = Texture;
}

void UNoolithParticleSubsystem::Tick(float DeltaTime)
{
	if (!Bookkeeping || !Gpu)
	{
		return;
	}
	EnsureDataTexture();
	// The frame's work from the core's bookkeeping, to the graphics card (or only its report read).
	NoolithGpuParticleFrame Frame;
	if (noolith_gpu_particles_flush(Bookkeeping.get(), bForceRender, &Frame))
	{
		Gpu->Run(Frame, DataTexture ? DataTexture->GameThread_GetRenderTargetResource() : nullptr);
	}
	else
	{
		Gpu->Poll();
	}
	bForceRender = false;
}

UStaticMesh* UNoolithParticleSubsystem::GetQuadMesh(uint32 Quads)
{
	const int32 Count = static_cast<int32>(FMath::RoundUpToPowerOfTwo(FMath::Max(16u, Quads)));
	if (TObjectPtr<UStaticMesh>* Found = QuadMeshes.Find(Count))
	{
		return *Found;
	}
	// One quad per particle slot: corner in UV0.x, slot in UV0.y + 1024 * UV1.x (exact in half floats).
	// The sprite material moves the corners (world position offset); the positions here only give
	// the mesh bounds of 100 m around the effect.
	constexpr float R = 10000.0f;
	FNoolithMeshData Data;
	Data.Positions.Reserve(Count * 4);
	for (int32 Q = 0; Q < Count; ++Q)
	{
		for (int32 C = 0; C < 4; ++C)
		{
			Data.Positions.Add(FVector3f((C & 1) ? R : -R, (C & 2) ? R : -R, (Q & 1) ? R : -R));
			Data.Normals.Add(FVector3f(0.0f, 0.0f, 1.0f));
			Data.Tangents.Add(FVector4f(1.0f, 0.0f, 0.0f, 1.0f));
			Data.UV0.Add(FVector2f(static_cast<float>(C), static_cast<float>(Q % 1024)));
			Data.UV1.Add(FVector2f(static_cast<float>(Q / 1024), 0.0f));
			Data.Colors.Add(FColor::White);
		}
		const uint32 B = static_cast<uint32>(Q) * 4u;
		Data.Indices.Append({B, B + 1u, B + 2u, B + 3u, B + 2u, B + 1u}); // X-Ray's QuadIB
	}
	FNoolithMeshSection Section;
	Section.IndexCount = static_cast<uint32>(Data.Indices.Num());
	Data.Sections.Add(Section);
	Data.Materials.AddDefaulted();
	FString Error;
	UStaticMesh* Mesh = FNoolithMeshLoader::BuildStaticMesh(Data, {nullptr}, FString::Printf(TEXT("ParticleQuads_%d"), Count), this, Error);
	if (!Mesh)
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: particle sprite mesh: %s"), *Error);
	}
	QuadMeshes.Add(Count, Mesh);
	return Mesh;
}

UMaterialInterface* UNoolithParticleSubsystem::GetSpriteMaterial(bool bAdditive)
{
	return LoadObject<UMaterialInterface>(nullptr, bAdditive
			? TEXT("/Game/Noolith/Materials/M_NoolithGpuParticleAdd.M_NoolithGpuParticleAdd")
			: TEXT("/Game/Noolith/Materials/M_NoolithGpuParticle.M_NoolithGpuParticle"),
		nullptr, LOAD_NoWarn | LOAD_Quiet);
}

bool UNoolithParticleSubsystem::GatherRegion(const FVector& Centre, FNoolithParticleRegion& Out)
{
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	if (!Surfaces)
	{
		return false;
	}
	TArray<FVector4f> Tris;
	const float CX = static_cast<float>(Centre.X), CY = static_cast<float>(Centre.Y), CZ = static_cast<float>(Centre.Z);
	// every static triangle, bushes too (CObjectSpace::RayPick against the whole static model)
	Surfaces->GatherTriangles(CX - RegionHalfSize, CY - RegionHalfSize, CX + RegionHalfSize, CY + RegionHalfSize,
		CZ - RegionHalfSize * 1.5f, CZ + RegionHalfSize * 1.5f, Tris, false);
	Out = FNoolithParticleRegion();
	Out.MinX = (CY - RegionHalfSize) * 0.01f; // X-Ray x = Unreal Y
	Out.MinZ = (CX - RegionHalfSize) * 0.01f; // X-Ray z = Unreal X
	Out.CellSize = 2.0f;
	Out.DimX = Out.DimZ = static_cast<uint32>(FMath::CeilToInt(RegionHalfSize * 2.0f * 0.01f / Out.CellSize));
	Out.Triangles.Reserve(Tris.Num() / 3 * 9);
	for (int32 T = 0; T + 2 < Tris.Num(); T += 3)
	{
		const FVector4f& A = Tris[T];
		const FVector4f& B = Tris[T + 1];
		const FVector4f& C = Tris[T + 2];
		Out.Triangles.Append({A.X, A.Y, A.Z, B.X, B.Y, B.Z, C.X, C.Y, C.Z});
	}
	return true;
}

// ---- Effect -------------------------------------------------------------------------------------

ANoolithParticles::ANoolithParticles()
{
	PrimaryActorTick.bCanEverTick = true;
	Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
}

std::shared_ptr<NoolithParticleLibrary> ANoolithParticles::GetLibrary(const UObject* WorldContext)
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(WorldContext);
	if (!Assets)
	{
		return nullptr;
	}
	const FString File = FPaths::Combine(Assets->GetGameDataDir(), TEXT("particles.xr"));
	if (File == GParticleLibraryFile)
	{
		return GParticleLibrary;
	}
	GParticleLibraryFile = File;
	GParticleLibrary.reset();
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s not found; no particle effects."), *File);
		return nullptr;
	}
	// (Effects whose actions don't decode are left out: it always gives a library.)
	GParticleLibrary = std::shared_ptr<NoolithParticleLibrary>(
		noolith_particles_load(NoolithStr{reinterpret_cast<const char*>(Bytes.GetData()), static_cast<size_t>(Bytes.Num())}), &noolith_particles_free);
	return GParticleLibrary;
}

void ANoolithParticles::XrayTransform(float M[16]) const
{
	// X-Ray Fmatrix rows i (right), j (up), k (forward), c: Unreal's Y, Z and X axes.
	const FTransform T = GetActorTransform();
	FMemory::Memzero(M, sizeof(float) * 16);
	ParticleToXray(T.GetUnitAxis(EAxis::Y) * T.GetScale3D().Y, 1.0f, &M[0]);
	ParticleToXray(T.GetUnitAxis(EAxis::Z) * T.GetScale3D().Z, 1.0f, &M[4]);
	ParticleToXray(T.GetUnitAxis(EAxis::X) * T.GetScale3D().X, 1.0f, &M[8]);
	ParticleToXray(T.GetLocation(), 0.01f, &M[12]);
	M[15] = 1.0f;
}

uint32 ANoolithParticles::FrameMS(float DeltaSeconds)
{
	// X-Ray counts frame time in whole milliseconds (Device.dwTimeDelta).
	CarryMS += FMath::Clamp(static_cast<double>(DeltaSeconds), 0.0, 1.0) * 1000.0;
	const uint32 MS = static_cast<uint32>(FMath::FloorToDouble(CarryMS));
	CarryMS -= MS;
	return MS;
}

void ANoolithParticles::SetSpritesHidden(bool bHide)
{
	if (bHide == bSpritesHidden)
	{
		return;
	}
	bSpritesHidden = bHide;
	for (UStaticMeshComponent* C : Sprites)
	{
		if (C)
		{
			C->SetVisibility(!bHide);
		}
	}
	if (Mesh)
	{
		Mesh->SetVisibility(!bHide);
	}
}

UMaterialInstanceDynamic* ANoolithParticles::MakeSpriteMaterial(size_t Effect, bool bGpu)
{
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	NoolithParticleEffectDef Def;
	if (!Library || !noolith_particles_effect(Library.get(), Effect, &Def))
	{
		return nullptr;
	}
	const FString Shader = NoolithToString(Def.shader).ToLower();
	const FString Texture = NoolithToString(Def.texture).ToLower();
	// Heat haze: X-Ray bends the picture behind these; there's no such pass here, so they're left out.
	if (!Assets || Texture.IsEmpty() || Texture.Contains(TEXT("distort")) || Shader.Contains(TEXT("distort")))
	{
		return nullptr;
	}
	const bool bAdditive = Shader.Contains(TEXT("add"));
	UMaterialInterface* Parent = nullptr;
	if (bGpu)
	{
		UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
		Parent = Particles ? Particles->GetSpriteMaterial(bAdditive) : nullptr;
	}
	else
	{
		Parent = LoadObject<UMaterialInterface>(nullptr, bAdditive
				? TEXT("/Game/Noolith/Materials/M_NoolithParticleAdd.M_NoolithParticleAdd")
				: TEXT("/Game/Noolith/Materials/M_NoolithParticle.M_NoolithParticle"),
			nullptr, LOAD_NoWarn | LOAD_Quiet);
	}
	if (!Parent)
	{
		return nullptr; // the base materials aren't made yet
	}
	UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Parent, this);
	if (UTexture* Tex = Assets->LoadTexture(Texture))
	{
		Instance->SetTextureParameterValue(TEXT("Base"), Tex);
	}
	Instance->SetScalarParameterValue(TEXT("UseAlpha"), Shader.Contains(TEXT("alpha")) ? 1.0f : 0.0f);
	return Instance;
}

bool ANoolithParticles::Play(const FString& EffectName, bool bInKeep)
{
	Library = GetLibrary(this);
	if (!Library)
	{
		return false;
	}
	Name = EffectName;
	bKeep = bInKeep;
	bFinished = false;
	FramesPlayed = 0;
	CarryMS = 0.0;
	AppliedTransform = GetActorTransform();
	const uint32 Seed = static_cast<uint32>(GetTypeHash(GetActorLocation()));
	UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
	if (Particles && Particles->GetGpu(true) && PlayGpu(EffectName, Seed))
	{
		return true;
	}
	return PlayCpu(EffectName, Seed);
}

void ANoolithParticles::Stop(bool bDeferred)
{
	if (GpuPlayer != NOOLITH_GPU_NONE)
	{
		UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
		if (NoolithGpuParticles* Gpu = Particles ? Particles->GetGpu(false) : nullptr)
		{
			float M[16];
			XrayTransform(M);
			noolith_gpu_particles_command(Gpu, GpuPlayer, NOOLITH_GPU_CMD_STOP | (bDeferred ? NOOLITH_GPU_CMD_STOP_DEFERRED : 0u), 0, M,
				ParticleStill);
		}
	}
	else if (Player)
	{
		noolith_particle_player_stop(Player.get(), bDeferred);
	}
}

void ANoolithParticles::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	if (GpuPlayer != NOOLITH_GPU_NONE)
	{
		TickGpu(DeltaSeconds);
	}
	else if (Player)
	{
		TickCpu(DeltaSeconds);
	}
}

void ANoolithParticles::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	if (GpuPlayer != NOOLITH_GPU_NONE)
	{
		UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
		if (NoolithGpuParticles* Gpu = Particles ? Particles->GetGpu(false) : nullptr)
		{
			noolith_gpu_particles_destroy_player(Gpu, GpuPlayer);
		}
		GpuPlayer = NOOLITH_GPU_NONE;
	}
	Player.reset();
	Super::EndPlay(EndPlayReason);
}

// ---- On the graphics card -----------------------------------------------------------------------

bool ANoolithParticles::PlayGpu(const FString& EffectName, uint32 Seed)
{
	UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
	NoolithGpuParticles* Gpu = Particles ? Particles->GetGpu(true) : nullptr;
	if (!Gpu || !Particles->GetSpriteMaterial(false) || !Particles->GetSpriteMaterial(true))
	{
		return false; // no sprite material yet (noolith.CreateBaseMaterials): on the CPU
	}
	const FNoolithUtf8 EffectText(EffectName);
	NoolithGpuParticlePlayer Made;
	if (!noolith_gpu_particles_create_player(Gpu, EffectText.Str(), Seed, &Made))
	{
		return false;
	}
	GpuPlayer = Made.player;
	bCollides = Made.collides;
	// (The batches live in the bookkeeping until its next player.)
	for (const NoolithGpuParticleBatch& Batch : MakeArrayView(Made.batches, static_cast<int32>(Made.batch_count)))
	{
		UMaterialInstanceDynamic* Material = MakeSpriteMaterial(Batch.def, true);
		UStaticMesh* Quads = Material ? Particles->GetQuadMesh(Batch.slots) : nullptr;
		if (!Quads)
		{
			continue;
		}
		Material->SetScalarParameterValue(TEXT("SlotBase"), static_cast<float>(Batch.slot_first));
		UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(this);
		Component->SetStaticMesh(Quads);
		Component->SetMobility(EComponentMobility::Movable);
		Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
		Component->SetCastShadow(false);
		Component->bReceivesDecals = false;
		Component->SetUsingAbsoluteRotation(true);
		Component->SetUsingAbsoluteScale(true);
		Component->SetupAttachment(Root);
		Component->RegisterComponent();
		Component->SetMaterial(0, Material);
		Sprites.Add(Component);
		SpriteMaterials.Add(Material);
	}
	AppliedData = nullptr;
	SetSpritesHidden(true); // until the render data is there
	float M[16];
	XrayTransform(M);
	// CParticlesObject: UpdateParent, then Play, which runs the first 33 ms at once
	noolith_gpu_particles_command(Gpu, GpuPlayer, NOOLITH_GPU_CMD_UPDATE_PARENT | NOOLITH_GPU_CMD_PLAY | NOOLITH_GPU_CMD_ON_FRAME, 33, M,
		ParticleStill);
	if (bCollides)
	{
		UpdateRegion();
	}
	return true;
}

void ANoolithParticles::UpdateRegion()
{
	UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
	if (!Particles)
	{
		return;
	}
	RegionCentre = GetActorLocation();
	FNoolithParticleRegion R;
	if (!Particles->GatherRegion(RegionCentre, R))
	{
		return;
	}
	// The core copies it.
	const NoolithParticleRegion View = R.View();
	if (GpuPlayer != NOOLITH_GPU_NONE)
	{
		if (NoolithGpuParticles* Gpu = Particles->GetGpu(false))
		{
			noolith_gpu_particles_set_region(Gpu, GpuPlayer, &View);
		}
	}
	else if (Player)
	{
		noolith_particle_player_set_region(Player.get(), &View);
	}
}

void ANoolithParticles::TickGpu(float DeltaSeconds)
{
	UWorld* World = GetWorld();
	UNoolithParticleSubsystem* Particles = UNoolithParticleSubsystem::Get(this);
	NoolithGpuParticles* Gpu = Particles ? Particles->GetGpu(false) : nullptr;
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!Gpu || !PC || !PC->PlayerCameraManager || bFinished)
	{
		return;
	}
	if (UTextureRenderTarget2D* Data = Particles->GetDataTexture(); Data != AppliedData)
	{
		AppliedData = Data;
		for (UMaterialInstanceDynamic* Material : SpriteMaterials)
		{
			Material->SetTextureParameterValue(TEXT("Data"), Data);
		}
	}
	const bool bShow = CVarNoolithParticles.GetValueOnGameThread() != 0;
	const float Range = CVarNoolithParticleDistance.GetValueOnGameThread() * 100.0f;
	const bool bNear = FVector::DistSquared(PC->PlayerCameraManager->GetCameraLocation(), GetActorLocation()) < Range * Range;
	bPaused = !bShow || !bNear;
	SetSpritesHidden(bPaused || AppliedData == nullptr);
	if (bPaused)
	{
		return; // nothing sent: it waits where it is
	}
	const uint32 MS = FrameMS(DeltaSeconds);
	uint32 Ops = NOOLITH_GPU_CMD_ON_FRAME;
	float M[16];
	float Velocity[3] = {0.0f, 0.0f, 0.0f};
	const FTransform T = GetActorTransform();
	if (!T.Equals(AppliedTransform, 0.01))
	{
		// UpdateParent with the emitter's velocity (X-Ray m/s), for sources that inherit it
		if (DeltaSeconds > 0.0f)
		{
			ParticleToXray((T.GetLocation() - AppliedTransform.GetLocation()) / DeltaSeconds, 0.01f, Velocity);
		}
		AppliedTransform = T;
		Ops |= NOOLITH_GPU_CMD_UPDATE_PARENT;
	}
	XrayTransform(M);
	noolith_gpu_particles_command(Gpu, GpuPlayer, Ops, MS, M, Velocity);
	if (bCollides && FVector::DistSquared(GetActorLocation(), RegionCentre) > RegionRefresh * RegionRefresh)
	{
		UpdateRegion();
	}
	if (++FramesPlayed > 4 && !Particles->IsGpuPlayerPlaying(GpuPlayer))
	{
		if (!bKeep)
		{
			Destroy();
			return;
		}
		bFinished = true;
		SetSpritesHidden(true);
	}
}

// ---- On the CPU ---------------------------------------------------------------------------------

bool ANoolithParticles::PlayCpu(const FString& EffectName, uint32 Seed)
{
	const FNoolithUtf8 EffectText(EffectName);
	Player.reset(noolith_particle_player_new(Library.get(), EffectText.Str(), Seed));
	if (!Player)
	{
		return false;
	}
	Mesh = NewObject<UProceduralMeshComponent>(this);
	Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Mesh->SetCastShadow(false);
	// Sprites are built in world space, so the mesh stays at the world origin wherever the actor is.
	Mesh->SetUsingAbsoluteLocation(true);
	Mesh->SetUsingAbsoluteRotation(true);
	Mesh->SetUsingAbsoluteScale(true);
	Mesh->SetupAttachment(Root);
	Mesh->RegisterComponent();
	SectionEffects.Reset();
	SectionMaterials.Reset();
	SectionVertexCounts.Reset();

	// An effect, or any of a group's (its items and their children), that collides.
	bCollides = noolith_particles_collides(Library.get(), EffectText.Str());
	if (bCollides)
	{
		UpdateRegion();
	}
	float M[16];
	XrayTransform(M);
	noolith_particle_player_update_parent(Player.get(), M, ParticleStill);
	noolith_particle_player_play(Player.get()); // runs the first 33 ms at once, as CParticlesObject::Play
	DrawCpu();
	return true;
}

void ANoolithParticles::TickCpu(float DeltaSeconds)
{
	UWorld* World = GetWorld();
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!PC || !PC->PlayerCameraManager || bFinished)
	{
		return;
	}
	const bool bShow = CVarNoolithParticles.GetValueOnGameThread() != 0;
	const float Range = CVarNoolithParticleDistance.GetValueOnGameThread() * 100.0f;
	const bool bNear = FVector::DistSquared(PC->PlayerCameraManager->GetCameraLocation(), GetActorLocation()) < Range * Range;
	bPaused = !bShow || !bNear;
	SetSpritesHidden(bPaused);
	if (bPaused)
	{
		return;
	}
	const FTransform T = GetActorTransform();
	if (!T.Equals(AppliedTransform, 0.01))
	{
		float V[3] = {};
		if (DeltaSeconds > 0.0f)
		{
			ParticleToXray((T.GetLocation() - AppliedTransform.GetLocation()) / DeltaSeconds, 0.01f, V);
		}
		AppliedTransform = T;
		float M[16];
		XrayTransform(M);
		noolith_particle_player_update_parent(Player.get(), M, V);
		if (bCollides && FVector::DistSquared(GetActorLocation(), RegionCentre) > RegionRefresh * RegionRefresh)
		{
			UpdateRegion();
		}
	}
	noolith_particle_player_on_frame(Player.get(), FrameMS(DeltaSeconds));
	DrawCpu();
	if (!noolith_particle_player_is_playing(Player.get()))
	{
		if (!bKeep)
		{
			Destroy();
			return;
		}
		bFinished = true;
		SetSpritesHidden(true);
	}
}

void ANoolithParticles::DrawCpu()
{
	const APlayerController* PC = GetWorld() ? GetWorld()->GetFirstPlayerController() : nullptr;
	if (!PC || !PC->PlayerCameraManager || !Mesh)
	{
		return;
	}
	const FRotationMatrix View(PC->PlayerCameraManager->GetCameraRotation());
	const FVector CamRight = View.GetUnitAxis(EAxis::Y), CamUp = View.GetUnitAxis(EAxis::Z), CamFwd = View.GetUnitAxis(EAxis::X);
	const FVector Facing = -CamFwd;

	struct FSection
	{
		TArray<FVector> Vertices;
		TArray<int32> Triangles;
		TArray<FVector2D> UVs;
		TArray<FColor> Colors;
	};
	TArray<FSection> Sections;
	Sections.SetNum(SectionEffects.Num());
	// Every particle of every effect playing, as the core lays its sprite out.
	struct FDrawn
	{
		size_t Effect;
		NoolithParticleSprite Sprite;
	};
	TArray<FDrawn> Drawn;
	noolith_particle_player_each_sprite(Player.get(), [](void* User, size_t Effect, const NoolithParticleSprite* Sprite)
	{
		static_cast<TArray<FDrawn>*>(User)->Add(FDrawn{Effect, *Sprite});
	}, &Drawn);
	for (const FDrawn& D : Drawn)
	{
		int32 S = SectionEffects.IndexOfByKey(D.Effect);
		if (S == INDEX_NONE)
		{
			S = SectionEffects.Add(D.Effect);
			SectionMaterials.Add(MakeSpriteMaterial(D.Effect, false));
			SectionVertexCounts.Add(-1);
			Sections.AddDefaulted();
		}
		if (!SectionMaterials[S])
		{
			continue;
		}
		FSection& Out = Sections[S];
		{
			// CParticleEffect::ParticleRenderStream / FillSprite
			const NoolithParticleSprite& Sp = D.Sprite;
			FVector TAxis = CamUp, RAxis = CamRight;
			if (Sp.mode == 1)
			{
				TAxis = ParticleFromXray(Sp.t, 1.0f);
				RAxis = FVector::CrossProduct(TAxis, CamFwd);
				const double L = RAxis.SizeSquared();
				if (L > UE_SMALL_NUMBER * UE_SMALL_NUMBER)
				{
					RAxis /= FMath::Sqrt(L);
				}
			}
			else if (Sp.mode == 2)
			{
				TAxis = ParticleFromXray(Sp.t, 1.0f);
				RAxis = ParticleFromXray(Sp.r, 1.0f);
			}
			const double R1 = Sp.rx * 100.0, R2 = Sp.ry * 100.0;
			const FVector Vr = (TAxis * Sp.sina + RAxis * Sp.cosa) * R1;
			const FVector Vt = (TAxis * Sp.cosa - RAxis * Sp.sina) * R2;
			const FVector A = Vt - Vr, B = Vt + Vr;
			const FVector Pos = ParticleFromXray(Sp.position, 100.0f);
			Out.Vertices.Add(Pos - B); Out.UVs.Add(FVector2D(Sp.uv[0], Sp.uv[3]));
			Out.Vertices.Add(Pos + A); Out.UVs.Add(FVector2D(Sp.uv[0], Sp.uv[1]));
			Out.Vertices.Add(Pos - A); Out.UVs.Add(FVector2D(Sp.uv[2], Sp.uv[3]));
			Out.Vertices.Add(Pos + B); Out.UVs.Add(FVector2D(Sp.uv[2], Sp.uv[1]));
			// The game's colours are in gamma space: into linear for Unreal.
			const FColor C(
				static_cast<uint8>(FMath::Clamp(FMath::Pow(Sp.color[0], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(FMath::Clamp(FMath::Pow(Sp.color[1], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(FMath::Clamp(FMath::Pow(Sp.color[2], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(Sp.color[3] * 255.0f));
			Out.Colors.Append({C, C, C, C}); // (the quads' triangles are made with the section: X-Ray's QuadIB)
		}
	}
	for (int32 S = 0; S < Sections.Num(); ++S)
	{
		FSection& Section = Sections[S];
		if (Section.Vertices.Num() == 0)
		{
			if (SectionVertexCounts[S] != 0)
			{
				Mesh->ClearMeshSection(S);
				SectionVertexCounts[S] = 0;
			}
			continue;
		}
		// The section holds room for a power of two of sprites, so a changing particle count only
		// updates it; the unused sprites are collapsed onto the first one's corner (no area, no bounds).
		const int32 Used = Section.Vertices.Num();
		const int32 Capacity = static_cast<int32>(FMath::RoundUpToPowerOfTwo(static_cast<uint32>(FMath::Max(Used / 4, 16)))) * 4;
		const bool bRecreate = SectionVertexCounts[S] < Used || SectionVertexCounts[S] > Capacity * 2;
		const int32 Size = bRecreate ? Capacity : SectionVertexCounts[S];
		const FVector Collapsed = Section.Vertices[0];
		Section.Vertices.Reserve(Size);
		Section.UVs.Reserve(Size);
		Section.Colors.Reserve(Size);
		while (Section.Vertices.Num() < Size)
		{
			Section.Vertices.Add(Collapsed);
			Section.UVs.Add(FVector2D::ZeroVector);
			Section.Colors.Add(FColor(0, 0, 0, 0));
		}
		TArray<FVector> Normals;
		Normals.Init(Facing, Size);
		if (!bRecreate)
		{
			Mesh->UpdateMeshSection(S, Section.Vertices, Normals, Section.UVs, Section.Colors, {});
		}
		else
		{
			Section.Triangles.Reset(Size / 4 * 6);
			for (int32 Base = 0; Base < Size; Base += 4)
			{
				Section.Triangles.Append({Base, Base + 1, Base + 2, Base + 3, Base + 2, Base + 1});
			}
			Mesh->CreateMeshSection(S, Section.Vertices, Section.Triangles, Normals, Section.UVs, Section.Colors, {}, false);
			Mesh->SetMaterial(S, SectionMaterials[S]);
			SectionVertexCounts[S] = Size;
		}
	}
}

static FAutoConsoleCommandWithWorldAndArgs GNoolithPlayParticles(
	TEXT("noolith.PlayParticles"),
	TEXT("noolith.PlayParticles <name> - play a game particle effect or group in front of the player, e.g. noolith.PlayParticles explosions\\\\gas_light"),
	FConsoleCommandWithWorldAndArgsDelegate::CreateLambda([](const TArray<FString>& Args, UWorld* World)
	{
		const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
		if (!PC || !PC->PlayerCameraManager || Args.Num() == 0)
		{
			UE_LOG(LogNoolith, Warning, TEXT("Usage (while playing): noolith.PlayParticles <name>"));
			return;
		}
		const FVector Where = PC->PlayerCameraManager->GetCameraLocation() + FRotator(0.0f, PC->PlayerCameraManager->GetCameraRotation().Yaw, 0.0f).Vector() * 400.0f;
		ANoolithParticles* Effect = World->SpawnActor<ANoolithParticles>(Where, FRotator::ZeroRotator);
		if (Effect && !Effect->Play(Args[0], false))
		{
			UE_LOG(LogNoolith, Warning, TEXT("Noolith: no particle effect or group %s"), *Args[0]);
			Effect->Destroy();
		}
	}));
