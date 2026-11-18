#include "NoolithCombat.h"
#include "NoolithLog.h"
#include "NoolithCharacter.h"
#include "NoolithLevelActor.h"
#include "NoolithParticles.h"
#include "NoolithScriptEngine.h"
#include "NoolithScripting.h"
#include "NoolithSkeletal.h"
#include "NoolithSound.h"
#include "NoolithSurfaces.h"

#include "NoolithData/GameMaterials.h"
#include "NoolithData/Ini.h"

#include "Components/CapsuleComponent.h"
#include "GameFramework/Character.h"
#include "Components/SkeletalMeshComponent.h"
#include "Engine/World.h"
#include "HAL/IConsoleManager.h"

static TAutoConsoleVariable<float> CVarNoolithBulletImpulseScale(TEXT("noolith.BulletImpulseScale"), 2.0f,
	TEXT("How hard bullets push loose objects: X-Ray's hit impulse times this, in kg cm/s."));

namespace
{
	FVector FromXray(const float P[3], float Scale = 100.0f)
	{
		return FVector(P[2], P[0], P[1]) * Scale;
	}

	void ToXray(const FVector& V, float Out[3], float Scale = 0.01f)
	{
		Out[0] = static_cast<float>(V.Y) * Scale;
		Out[1] = static_cast<float>(V.Z) * Scale;
		Out[2] = static_cast<float>(V.X) * Scale;
	}

	FNoolithScriptEngine* ScriptEngineOf(const UWorld* World)
	{
		const UNoolithScriptSubsystem* Scripts = UNoolithScriptSubsystem::Get(World);
		return Scripts ? Scripts->GetEngine() : nullptr;
	}

	/** Where a segment first meets a character's capsule (its axis within the radius), if it does. */
	bool SegmentHitsCapsule(const FVector& A, const FVector& B, const ACharacter* Character, FVector& Out)
	{
		const UCapsuleComponent* Capsule = Character ? Character->GetCapsuleComponent() : nullptr;
		if (!Capsule)
		{
			return false;
		}
		const float Radius = Capsule->GetScaledCapsuleRadius();
		const float HalfHeight = Capsule->GetScaledCapsuleHalfHeight();
		const FVector Centre = Capsule->GetComponentLocation();
		const FVector Bottom = Centre - FVector(0.0f, 0.0f, HalfHeight - Radius), Top = Centre + FVector(0.0f, 0.0f, HalfHeight - Radius);
		FVector OnSegment, OnAxis;
		FMath::SegmentDistToSegmentSafe(A, B, Bottom, Top, OnSegment, OnAxis);
		if (FVector::Dist(OnSegment, OnAxis) > Radius)
		{
			return false;
		}
		// Back along the segment to the capsule's surface.
		const FVector Dir = (B - A).GetSafeNormal();
		const float Back = FMath::Sqrt(FMath::Max(0.0f, Radius * Radius - static_cast<float>(FVector::DistSquared(OnSegment, OnAxis))));
		Out = OnSegment - Dir * Back;
		return true;
	}

	/** A random entry of a list (X-Ray picks impact sounds and particles at random). */
	const std::string* Pick(const std::vector<std::string>& List)
	{
		return List.empty() ? nullptr : &List[static_cast<size_t>(noolith::game::RandomInt(static_cast<int>(List.size())))];
	}
}

// --- Health --------------------------------------------------------------------------------------

UNoolithHealthComponent::UNoolithHealthComponent()
{
	PrimaryComponentTick.bCanEverTick = true;
	PrimaryComponentTick.TickInterval = 0.25f; // bleeding and healing are slow
}

UNoolithHealthComponent* UNoolithHealthComponent::AddTo(ANoolithAnimatedModel* Model, const FString& InSection, const noolith::Ini* Ini)
{
	if (!Model || InSection.IsEmpty() || !Ini)
	{
		return nullptr;
	}
	const std::string S = TCHAR_TO_UTF8(*InSection.ToLower());
	if (!Ini->SectionExist(S))
	{
		return nullptr;
	}
	UNoolithHealthComponent* Health = NewObject<UNoolithHealthComponent>(Model, TEXT("Health"));
	Health->Section = InSection;
	Health->Condition.Load(*Ini, S);
	// What its body is to a bullet: stalkers are human; monsters by their build (X-Ray's bones' materials).
	const std::string* Class = Ini->ReadString(S, "class");
	const bool bStalker = Class && (*Class == "AI_STL_S" || *Class == "AI_STL");
	Health->BodyMaterial = bStalker ? TEXT("creatures\\human") : TEXT("creatures\\medium");
	if (const std::string* Bones = Ini->ReadString(S, "bones_protection_sect"))
	{
		Health->BoneArmor.formula = noolith::game::BoneProtections::Formula::Npc;
		Health->BoneArmor.Load(*Ini, *Bones);
		Health->bHasBoneArmor = true;
		Health->Condition.boneArmor = &Health->BoneArmor;
	}
	Health->RegisterComponent();
	Model->EnableHitBody(true);
	return Health;
}

bool UNoolithHealthComponent::ApplyHit(const noolith::game::Hit& Hit)
{
	if (bDead)
	{
		return false;
	}
	Condition.ApplyHit(Hit);
	if (!Condition.Alive())
	{
		Die();
		return true;
	}
	return false;
}

FString UNoolithHealthComponent::BoneAt(const FVector& Point) const
{
	const ANoolithAnimatedModel* Model = Cast<ANoolithAnimatedModel>(GetOwner());
	const USkeletalMeshComponent* Mesh = Model ? Model->GetMesh() : nullptr;
	if (!Mesh)
	{
		return FString();
	}
	FVector Unused;
	const FName Bone = Mesh->FindClosestBone(Point, &Unused);
	return Bone.IsNone() ? FString() : Bone.ToString().ToLower();
}

void UNoolithHealthComponent::TickComponent(float DeltaTime, ELevelTick TickType, FActorComponentTickFunction* ThisTickFunction)
{
	Super::TickComponent(DeltaTime, TickType, ThisTickFunction);
	if (bDead)
	{
		return;
	}
	// The game's clock: wounds bleed, health comes back.
	Condition.Update(DeltaTime * TimeFactor);
	if (!Condition.Alive())
	{
		Die();
	}
}

void UNoolithHealthComponent::Die(bool bNotify)
{
	if (bDead)
	{
		return;
	}
	bDead = true;
	SetComponentTickEnabled(false);
	if (ANoolithAnimatedModel* Model = Cast<ANoolithAnimatedModel>(GetOwner()))
	{
		Model->PlayDeath();
		Model->EnableHitBody(false);
	}
	if (bNotify && OnDied)
	{
		OnDied(Condition.lastHitter);
	}
}

void UNoolithHealthComponent::SetDead()
{
	Condition.health = 0.0f;
	Die(false);
}

// --- Bullets -------------------------------------------------------------------------------------

UNoolithBulletSubsystem* UNoolithBulletSubsystem::Get(const UWorld* World)
{
	return World ? World->GetSubsystem<UNoolithBulletSubsystem>() : nullptr;
}

TStatId UNoolithBulletSubsystem::GetStatId() const
{
	RETURN_QUICK_DECLARE_CYCLE_STAT(UNoolithBulletSubsystem, STATGROUP_Tickables);
}

bool UNoolithBulletSubsystem::DoesSupportWorldType(const EWorldType::Type WorldType) const
{
	return WorldType == EWorldType::Game || WorldType == EWorldType::PIE;
}

void UNoolithBulletSubsystem::Deinitialize()
{
	Flights.Reset();
	Super::Deinitialize();
}

void UNoolithBulletSubsystem::Fire(const TArray<noolith::game::Shot>& Shots, AActor* Shooter, const noolith::game::BallisticsConfig& Config)
{
	for (const noolith::game::Shot& Shot : Shots)
	{
		FFlight& Flight = Flights.AddDefaulted_GetRef();
		Flight.Bullet = std::make_shared<noolith::game::Bullet>(Shot, Config);
		Flight.Shooter = Shooter;
	}
}

void UNoolithBulletSubsystem::Tick(float DeltaTime)
{
	if (DeltaTime <= 0.0f || Flights.Num() == 0)
	{
		return;
	}
	for (int32 I = Flights.Num() - 1; I >= 0; --I)
	{
		if (!Step(Flights[I], DeltaTime))
		{
			Flights.RemoveAtSwap(I);
		}
	}
}

int32 UNoolithBulletSubsystem::MaterialOf(const FHitResult& Hit) const
{
	// The level's own collision: the triangle's game material from the converted collision cells.
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(GetWorld());
	if (!Surfaces || !Cast<ANoolithLevelActor>(Hit.GetActor()))
	{
		return INDEX_NONE;
	}
	FNoolithSurfaceHit Surface;
	return Surfaces->FindMaterialAt(Hit.ImpactPoint, Surface) ? Surface.MaterialIndex : INDEX_NONE;
}

void UNoolithBulletSubsystem::PlayImpact(const FVector& Point, const FVector& Normal, int32 MaterialIndex)
{
	UWorld* World = GetWorld();
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World);
	const noolith::GameMaterialLibrary* Library = Surfaces ? Surfaces->GetMaterials() : nullptr;
	if (!World || !Library || MaterialIndex == INDEX_NONE)
	{
		return;
	}
	if (!bBulletMaterialLooked)
	{
		bBulletMaterialLooked = true;
		BulletMaterial = Library->IndexOf("objects\\bullet");
	}
	// The material pair (the bullet's and the surface's): its particles and sound (CBulletManager::DynamicObjectHit / StaticObjectHit).
	const noolith::GameMaterialPair* Pair = BulletMaterial >= 0 ? Library->Pair(BulletMaterial, MaterialIndex) : nullptr;
	if (!Pair)
	{
		return;
	}
	if (const std::string* Particles = Pick(Pair->collideParticles))
	{
		FActorSpawnParameters Params;
		Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
		const FTransform Where(FRotationMatrix::MakeFromX(Normal).Rotator(), Point);
		if (ANoolithParticles* Effect = World->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), Where, Params))
		{
			if (!Effect->Play(UTF8_TO_TCHAR(Particles->c_str()), false))
			{
				Effect->Destroy();
			}
		}
	}
	if (const std::string* Sound = Pick(Pair->collideSounds))
	{
		if (UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(World))
		{
			Sounds->Play(UTF8_TO_TCHAR(Sound->c_str()), &Point);
		}
	}
}

bool UNoolithBulletSubsystem::Step(FFlight& Flight, float DeltaTime)
{
	UWorld* World = GetWorld();
	noolith::game::Bullet& Bullet = *Flight.Bullet;
	float FromX[3], ToX[3];
	const bool bFlying = Bullet.Advance(DeltaTime, FromX, ToX);
	const FVector From = FromXray(FromX), To = FromXray(ToX);
	if (!World || (!bFlying && From.Equals(To)))
	{
		return false;
	}
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World);
	const noolith::GameMaterialLibrary* Library = Surfaces ? Surfaces->GetMaterials() : nullptr;

	FCollisionQueryParams Params(SCENE_QUERY_STAT(NoolithBullet), true);
	if (AActor* Shooter = Flight.Shooter.Get())
	{
		Params.AddIgnoredActor(Shooter);
	}
	for (const TWeakObjectPtr<AActor>& Ignored : Flight.Ignored)
	{
		if (AActor* A = Ignored.Get())
		{
			Params.AddIgnoredActor(A);
		}
	}
	// A stretch meets one thing at most per frame (a bullet through it or off it flies on next frame),
	// but what doesn't stop bullets at all (bushes) is traced past.
	FVector Start = From;
	for (int32 Guard = 0; Guard < 4; ++Guard)
	{
		FHitResult Hit;
		bool bHit = World->LineTraceSingleByChannel(Hit, Start, To, ECC_Visibility, Params);
		// The player's capsule doesn't block visibility traces: tested on its own, in front of what the trace hit.
		ANoolithCharacter* Player = ANoolithCharacter::GetLocal(World);
		if (Player && Player != Flight.Shooter.Get() && !Flight.Ignored.Contains(TWeakObjectPtr<AActor>(Player)))
		{
			FVector PlayerPoint;
			if (SegmentHitsCapsule(Start, bHit ? Hit.ImpactPoint : To, Player, PlayerPoint))
			{
				Hit = FHitResult(Player, Player->GetCapsuleComponent(), PlayerPoint, (Start - PlayerPoint).GetSafeNormal());
				bHit = true;
			}
		}
		if (!bHit)
		{
			return !Bullet.Done();
		}
		AActor* HitActor = Hit.GetActor();
		float PointX[3], NormalX[3];
		ToXray(Hit.ImpactPoint, PointX);
		ToXray(Hit.ImpactNormal, NormalX, 1.0f);
		const FVector Direction = (To - From).GetSafeNormal();

		// The player: a bullet at them only hits as often as the difficulty's hit probability says.
		if (ANoolithCharacter* HitPlayer = Cast<ANoolithCharacter>(HitActor))
		{
			FNoolithScriptEngine* Engine = ScriptEngineOf(World);
			const float Probability = Engine ? Engine->GetActorHitProbability() : 1.0f;
			const float Distance = static_cast<float>(FVector::Dist(From, Hit.ImpactPoint)) * 0.01f;
			if (!Bullet.HitsActor(Probability, Probability, 1.0f, Distance))
			{
				Flight.Ignored.Add(HitPlayer);
				Params.AddIgnoredActor(HitPlayer);
				continue;
			}
			const int32 Body = Library ? Library->IndexOf("creatures\\actor") : INDEX_NONE;
			const noolith::GameMaterial* Material = Surfaces ? Surfaces->GetMaterial(Body) : nullptr;
			const noolith::game::Bullet::Impact Impact = Bullet.HitSurface(PointX, NormalX, Material);
			if (Engine)
			{
				Engine->HitActor(Bullet.MakeHit(Impact, std::string("bip01_spine")));
			}
			PlayImpact(Hit.ImpactPoint, Hit.ImpactNormal, Body);
			Flight.Ignored.Add(HitPlayer);
			return !Bullet.Done();
		}

		// Something alive: the bone nearest the hit takes it.
		UNoolithHealthComponent* Health = HitActor ? HitActor->FindComponentByClass<UNoolithHealthComponent>() : nullptr;
		int32 MaterialIndex = INDEX_NONE;
		if (Health && Library)
		{
			MaterialIndex = Library->IndexOf(TCHAR_TO_UTF8(*Health->GetBodyMaterial()));
		}
		else
		{
			MaterialIndex = MaterialOf(Hit);
		}
		const noolith::GameMaterial* Material = Surfaces ? Surfaces->GetMaterial(MaterialIndex) : nullptr;
		const noolith::game::Bullet::Impact Impact = Bullet.HitSurface(PointX, NormalX, Material);
		if (Health)
		{
			Health->ApplyHit(Bullet.MakeHit(Impact, TCHAR_TO_UTF8(*Health->BoneAt(Hit.ImpactPoint))));
			Flight.Ignored.Add(HitActor); // through a body once
		}
		// Loose things are pushed by the energy the bullet left in them.
		if (UPrimitiveComponent* Component = Hit.GetComponent(); Component && Component->IsSimulatingPhysics() && Impact.impulse > 0.0f)
		{
			Component->AddImpulseAtLocation(Direction * Impact.impulse * CVarNoolithBulletImpulseScale.GetValueOnGameThread(), Hit.ImpactPoint, Hit.BoneName);
		}
		if (!Impact.passed)
		{
			PlayImpact(Hit.ImpactPoint, Hit.ImpactNormal, MaterialIndex);
		}
		if (Impact.passed)
		{
			// Bushes: through without a stop; the rest of this stretch goes on past them.
			Start = Hit.ImpactPoint + Direction * 2.0f;
			continue;
		}
		return !Bullet.Done();
	}
	return !Bullet.Done();
}
