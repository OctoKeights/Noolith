#include "NoolithParticles.h"
#include "Noolith.h"
#include "NoolithAssetSubsystem.h"

#include "NoolithData/Particles.h"

#include "Camera/PlayerCameraManager.h"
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
	FString GLibraryFile;
	std::shared_ptr<noolith::ParticleLibrary> GLibrary;

	/** Unreal (cm; X forward, Y right, Z up) -> X-Ray (m; x right, y up, z forward) */
	void ToXray(const FVector& V, float Scale, float* Out)
	{
		Out[0] = static_cast<float>(V.Y) * Scale;
		Out[1] = static_cast<float>(V.Z) * Scale;
		Out[2] = static_cast<float>(V.X) * Scale;
	}

	FVector FromXray(const noolith::PVec& P)
	{
		return FVector(P.z, P.x, P.y) * 100.0f;
	}
}

ANoolithParticles::ANoolithParticles()
{
	PrimaryActorTick.bCanEverTick = true;
	USceneComponent* Root = CreateDefaultSubobject<USceneComponent>(TEXT("Root"));
	SetRootComponent(Root);
	Mesh = CreateDefaultSubobject<UProceduralMeshComponent>(TEXT("Sprites"));
	Mesh->SetupAttachment(Root);
	Mesh->SetCollisionEnabled(ECollisionEnabled::NoCollision);
	Mesh->SetCastShadow(false);
	// Sprites are built in world space, so the mesh stays at the world origin wherever the actor is.
	Mesh->SetUsingAbsoluteLocation(true);
	Mesh->SetUsingAbsoluteRotation(true);
	Mesh->SetUsingAbsoluteScale(true);
}

std::shared_ptr<noolith::ParticleLibrary> ANoolithParticles::GetLibrary(const UObject* WorldContext)
{
	const UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(WorldContext);
	if (!Assets)
	{
		return nullptr;
	}
	const FString File = FPaths::Combine(Assets->GetGameDataDir(), TEXT("particles.xr"));
	if (File == GLibraryFile)
	{
		return GLibrary;
	}
	GLibraryFile = File;
	GLibrary.reset();
	TArray<uint8> Bytes;
	if (!FFileHelper::LoadFileToArray(Bytes, *File))
	{
		UE_LOG(LogNoolith, Warning, TEXT("Noolith: %s not found; no particle effects."), *File);
		return nullptr;
	}
	auto NewLibrary = std::make_shared<noolith::ParticleLibrary>();
	NewLibrary->Load(noolith::Bytes(Bytes.GetData(), Bytes.GetData() + Bytes.Num()));
	UE_LOG(LogNoolith, Log, TEXT("Noolith: %d particle effects, %d groups"),
		static_cast<int32>(NewLibrary->EffectCount()), static_cast<int32>(NewLibrary->GroupCount()));
	GLibrary = NewLibrary;
	return GLibrary;
}

bool ANoolithParticles::Play(const FString& EffectName, bool bInLoop)
{
	Library = GetLibrary(this);
	if (!Library)
	{
		return false;
	}
	auto NewPlayer = std::make_shared<noolith::ParticlePlayer>();
	if (!NewPlayer->Start(*Library, TCHAR_TO_UTF8(*EffectName), bInLoop, static_cast<uint32>(GetTypeHash(GetActorLocation()))))
	{
		UE_LOG(LogNoolith, Verbose, TEXT("Noolith: no particle effect %s"), *EffectName);
		return false;
	}
	Player = NewPlayer;
	Name = EffectName;
	bLoop = bInLoop;
	AppliedTransform = FTransform::Identity;
	UpdateTransform();

	// One mesh section per effect, with its texture and blend.
	UNoolithAssetSubsystem* Assets = UNoolithAssetSubsystem::Get(this);
	UMaterialInterface* Blend = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithParticle.M_NoolithParticle"), nullptr, LOAD_NoWarn | LOAD_Quiet);
	UMaterialInterface* Add = LoadObject<UMaterialInterface>(nullptr, TEXT("/Game/Noolith/Materials/M_NoolithParticleAdd.M_NoolithParticleAdd"), nullptr, LOAD_NoWarn | LOAD_Quiet);
	SectionMaterials.Reset();
	SectionVertexCounts.Reset();
	SectionHidden.Reset();
	for (const auto& Emitter : Player->Emitters())
	{
		UMaterialInterface* Material = nullptr;
		bool bHidden = !Emitter;
		if (Emitter)
		{
			const FString Shader = FString(UTF8_TO_TCHAR(Emitter->Def().shader.c_str())).ToLower();
			const FString Texture = FString(UTF8_TO_TCHAR(Emitter->Def().texture.c_str())).ToLower();
			// Heat haze: X-Ray bends the picture behind these; there's no such pass here, so they're left out.
			bHidden = Texture.Contains(TEXT("distort")) || Shader.Contains(TEXT("distort")) || Texture.IsEmpty();
			const bool bAdditive = Shader.Contains(TEXT("add"));
			UMaterialInterface* Parent = bAdditive ? Add : Blend;
			if (!bHidden && Parent && Assets)
			{
				UMaterialInstanceDynamic* Instance = UMaterialInstanceDynamic::Create(Parent, this);
				if (UTexture* Tex = Assets->LoadTexture(Texture))
				{
					Instance->SetTextureParameterValue(TEXT("Base"), Tex);
				}
				Instance->SetScalarParameterValue(TEXT("UseAlpha"), Shader.Contains(TEXT("alpha")) ? 1.0f : 0.0f);
				Material = Instance;
			}
			else if (!Parent)
			{
				bHidden = true; // noolith.CreateBaseMaterials hasn't made the particle materials yet
			}
		}
		SectionMaterials.Add(Material);
		SectionVertexCounts.Add(-1);
		SectionHidden.Add(bHidden);
	}
	return true;
}

void ANoolithParticles::Stop(bool bDeferred)
{
	if (Player)
	{
		Player->Stop(bDeferred);
	}
}

void ANoolithParticles::UpdateTransform()
{
	const FTransform T = GetActorTransform();
	if (!Player || T.Equals(AppliedTransform, 0.1))
	{
		return;
	}
	AppliedTransform = T;
	// X-Ray Fmatrix rows i (right), j (up), k (forward), c: Unreal's Y, Z and X axes.
	float M[16] = {};
	ToXray(T.GetUnitAxis(EAxis::Y) * T.GetScale3D().Y, 1.0f, &M[0]);
	ToXray(T.GetUnitAxis(EAxis::Z) * T.GetScale3D().Z, 1.0f, &M[4]);
	ToXray(T.GetUnitAxis(EAxis::X) * T.GetScale3D().X, 1.0f, &M[8]);
	ToXray(T.GetLocation(), 0.01f, &M[12]);
	M[15] = 1.0f;
	Player->SetTransform(M);
}

void ANoolithParticles::Tick(float DeltaSeconds)
{
	Super::Tick(DeltaSeconds);
	UWorld* World = GetWorld();
	const APlayerController* PC = World ? World->GetFirstPlayerController() : nullptr;
	if (!Player || !PC || !PC->PlayerCameraManager)
	{
		return;
	}
	const bool bShow = CVarNoolithParticles.GetValueOnGameThread() != 0;
	const float Range = CVarNoolithParticleDistance.GetValueOnGameThread() * 100.0f;
	const bool bNear = FVector::DistSquared(PC->PlayerCameraManager->GetCameraLocation(), GetActorLocation()) < Range * Range;
	if (!bShow || !bNear)
	{
		if (!bPaused)
		{
			bPaused = true;
			Mesh->SetVisibility(false);
		}
		return;
	}
	if (bPaused)
	{
		bPaused = false;
		Mesh->SetVisibility(true);
	}
	UpdateTransform();
	Player->Update(DeltaSeconds);
	Draw();
	if (!bLoop && !Player->Alive())
	{
		Destroy();
	}
}

void ANoolithParticles::Draw()
{
	const APlayerController* PC = GetWorld()->GetFirstPlayerController();
	const FRotator View = PC->PlayerCameraManager->GetCameraRotation();
	const FVector Right = FRotationMatrix(View).GetUnitAxis(EAxis::Y);
	const FVector Top = FRotationMatrix(View).GetUnitAxis(EAxis::Z);
	const FVector Facing = -View.Vector();

	const auto& Emitters = Player->Emitters();
	for (int32 S = 0; S < Emitters.Num() && S < SectionMaterials.Num(); ++S)
	{
		const noolith::ParticleEmitter* E = Emitters[S].get();
		if (!E || SectionHidden[S])
		{
			continue;
		}
		const auto& Particles = E->Particles();
		const noolith::ParticleEffectDef& Def = E->Def();
		const int32 Count = static_cast<int32>(Particles.size());

		TArray<FVector> Vertices;
		TArray<int32> Triangles;
		TArray<FVector> Normals;
		TArray<FVector2D> UVs;
		TArray<FColor> Colors;
		Vertices.Reserve(Count * 4);
		UVs.Reserve(Count * 4);
		Colors.Reserve(Count * 4);
		Normals.Init(Facing, Count * 4);
		for (int32 i = 0; i < Count; ++i)
		{
			const noolith::Particle& P = Particles[i];
			float UV[4];
			E->FrameUV(P, UV);
			// CParticleEffect::ParticleRenderStream / FillSprite: half sizes (m), optional stretch with speed.
			float R1 = P.size.x * 0.5f, R2 = P.size.y * 0.5f;
			if (Def.flags & noolith::ParticleEffectDef::VelocityScale)
			{
				const float Speed = FMath::Sqrt(P.vel.x * P.vel.x + P.vel.y * P.vel.y + P.vel.z * P.vel.z);
				R1 += Speed * Def.velocityScale[0];
				R2 += Speed * Def.velocityScale[1];
			}
			R1 *= 100.0f;
			R2 *= 100.0f;
			const float SinA = FMath::Sin(P.rot), CosA = FMath::Cos(P.rot);
			const FVector Vr = Top * (R1 * SinA) + Right * (R1 * CosA);
			const FVector Vt = Top * (R2 * CosA) - Right * (R2 * SinA);
			const FVector A = Vt - Vr, B = Vt + Vr;
			const FVector Pos = FromXray(P.pos);
			const int32 Base = Vertices.Num();
			Vertices.Add(Pos - B); UVs.Add(FVector2D(UV[0], UV[3]));
			Vertices.Add(Pos + A); UVs.Add(FVector2D(UV[0], UV[1]));
			Vertices.Add(Pos - A); UVs.Add(FVector2D(UV[2], UV[3]));
			Vertices.Add(Pos + B); UVs.Add(FVector2D(UV[2], UV[1]));
			// The game's colours are in gamma space: into linear for Unreal.
			const FColor C(
				static_cast<uint8>(FMath::Clamp(FMath::Pow(P.color[0], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(FMath::Clamp(FMath::Pow(P.color[1], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(FMath::Clamp(FMath::Pow(P.color[2], 2.2f), 0.0f, 1.0f) * 255.0f),
				static_cast<uint8>(FMath::Clamp(P.color[3], 0.0f, 1.0f) * 255.0f));
			Colors.Add(C); Colors.Add(C); Colors.Add(C); Colors.Add(C);
			Triangles.Append({Base, Base + 1, Base + 2, Base + 3, Base + 2, Base + 1});
		}
		if (Count == 0)
		{
			if (SectionVertexCounts[S] != 0)
			{
				Mesh->ClearMeshSection(S);
				SectionVertexCounts[S] = 0;
			}
			continue;
		}
		if (SectionVertexCounts[S] == Vertices.Num())
		{
			Mesh->UpdateMeshSection(S, Vertices, Normals, UVs, Colors, {});
		}
		else
		{
			Mesh->CreateMeshSection(S, Vertices, Triangles, Normals, UVs, Colors, {}, false);
			Mesh->SetMaterial(S, SectionMaterials[S]);
			SectionVertexCounts[S] = Vertices.Num();
		}
	}
}

void ANoolithParticles::EndPlay(const EEndPlayReason::Type EndPlayReason)
{
	Player.reset();
	Super::EndPlay(EndPlayReason);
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
