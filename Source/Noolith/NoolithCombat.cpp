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
#include "NoolithText.h"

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

	/** A random entry of a list (X-Ray picks impact sounds and particles at random, from the game's generator). */
	const FString* PickImpactName(const TArray<FString>& List)
	{
		return List.Num() == 0 ? nullptr : &List[noolith_random_int(List.Num())];
	}
}

// --- Health --------------------------------------------------------------------------------------

UNoolithHealthComponent::UNoolithHealthComponent()
{
	PrimaryComponentTick.bCanEverTick = true;
	PrimaryComponentTick.TickInterval = 0.25f; // bleeding and healing are slow
}

UNoolithHealthComponent* UNoolithHealthComponent::AddTo(ANoolithAnimatedModel* Model, const FString& InSection, const NoolithIni* Ini)
{
	if (!Model || InSection.IsEmpty() || !Ini)
	{
		return nullptr;
	}
	// Its condition, immunities and bones' armour; what its body is to a bullet (stalkers are
	// human, monsters by their build). Null without such a section.
	const FNoolithUtf8 SectionText(InSection);
	NoolithCreature* Handle = noolith_creature_new(Ini, SectionText.Str());
	if (!Handle)
	{
		return nullptr;
	}
	UNoolithHealthComponent* Health = NewObject<UNoolithHealthComponent>(Model, TEXT("Health"));
	Health->Creature.reset(Handle);
	Health->Section = InSection;
	Health->BodyMaterial = NoolithToString(noolith_creature_body_material(Handle));
	Health->RegisterComponent();
	Model->EnableHitBody(true);
	return Health;
}

bool UNoolithHealthComponent::ApplyHit(const NoolithHit& Hit)
{
	if (bDead || !Creature)
	{
		return false;
	}
	noolith_creature_hit(Creature.get(), &Hit);
	if (!noolith_creature_alive(Creature.get()))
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
	if (bDead || !Creature)
	{
		return;
	}
	// The game's clock: wounds bleed, health comes back.
	noolith_creature_update(Creature.get(), DeltaTime * TimeFactor);
	if (!noolith_creature_alive(Creature.get()))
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
		OnDied(Creature ? noolith_creature_last_hitter(Creature.get()) : 0xFFFFu);
	}
}

void UNoolithHealthComponent::SetDead()
{
	if (Creature)
	{
		noolith_creature_set_dead(Creature.get());
	}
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

void UNoolithBulletSubsystem::Fire(const TArray<NoolithShot>& Shots, AActor* Shooter, const NoolithBallistics& Ballistics)
{
	for (const NoolithShot& Shot : Shots)
	{
		NoolithBullet* Bullet = noolith_bullet_new(&Shot, &Ballistics);
		if (!Bullet)
		{
			continue;
		}
		FFlight& Flight = Flights.AddDefaulted_GetRef();
		Flight.Bullet = std::shared_ptr<NoolithBullet>(Bullet, &noolith_bullet_free);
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
	if (!World || !Surfaces || !Surfaces->GetMaterials() || MaterialIndex == INDEX_NONE)
	{
		return;
	}
	if (!bBulletMaterialLooked)
	{
		bBulletMaterialLooked = true;
		BulletMaterial = Surfaces->FindMaterial(TEXT("objects\\bullet"));
	}
	// The material pair (the bullet's and the surface's): its particles and sound (CBulletManager::DynamicObjectHit / StaticObjectHit).
	TArray<FString> PairParticles, PairSounds;
	if (BulletMaterial < 0 || !Surfaces->GetPairList(BulletMaterial, MaterialIndex, NOOLITH_PAIR_COLLIDE_PARTICLES, PairParticles))
	{
		return;
	}
	Surfaces->GetPairList(BulletMaterial, MaterialIndex, NOOLITH_PAIR_COLLIDE_SOUNDS, PairSounds);
	if (const FString* Particles = PickImpactName(PairParticles))
	{
		FActorSpawnParameters Params;
		Params.SpawnCollisionHandlingOverride = ESpawnActorCollisionHandlingMethod::AlwaysSpawn;
		const FTransform Where(FRotationMatrix::MakeFromX(Normal).Rotator(), Point);
		if (ANoolithParticles* Effect = World->SpawnActor<ANoolithParticles>(ANoolithParticles::StaticClass(), Where, Params))
		{
			if (!Effect->Play(*Particles, false))
			{
				Effect->Destroy();
			}
		}
	}
	if (const FString* Sound = PickImpactName(PairSounds))
	{
		if (UNoolithSoundSubsystem* Sounds = UNoolithSoundSubsystem::Get(World))
		{
			Sounds->Play(*Sound, &Point);
		}
	}
}

bool UNoolithBulletSubsystem::Step(FFlight& Flight, float DeltaTime)
{
	UWorld* World = GetWorld();
	const NoolithBullet* Bullet = Flight.Bullet.get();
	float FromX[3], ToX[3];
	const bool bFlying = noolith_bullet_advance(Bullet, DeltaTime, FromX, ToX);
	const FVector From = FromXray(FromX), To = FromXray(ToX);
	if (!World || (!bFlying && From.Equals(To)))
	{
		return false;
	}
	UNoolithSurfaceSubsystem* Surfaces = UNoolithSurfaceSubsystem::Get(World);
	const NoolithMaterials* Library = Surfaces ? Surfaces->GetMaterials() : nullptr;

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
			return !noolith_bullet_done(Bullet);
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
			if (!noolith_bullet_hits_actor(Bullet, Probability, Probability, 1.0f, Distance))
			{
				Flight.Ignored.Add(HitPlayer);
				Params.AddIgnoredActor(HitPlayer);
				continue;
			}
			const int32 Body = Library ? Surfaces->FindMaterial(TEXT("creatures\\actor")) : INDEX_NONE;
			NoolithImpact Impact = {};
			noolith_bullet_hit_surface(Bullet, PointX, NormalX, Library, Body, &Impact);
			NoolithHit ActorHit = {};
			if (Engine && noolith_bullet_make_hit(Bullet, &Impact, noolith_str("bip01_spine"), &ActorHit))
			{
				Engine->HitActor(ActorHit);
			}
			PlayImpact(Hit.ImpactPoint, Hit.ImpactNormal, Body);
			Flight.Ignored.Add(HitPlayer);
			return !noolith_bullet_done(Bullet);
		}

		// Something alive: the bone nearest the hit takes it.
		UNoolithHealthComponent* Health = HitActor ? HitActor->FindComponentByClass<UNoolithHealthComponent>() : nullptr;
		int32 MaterialIndex = INDEX_NONE;
		if (Health && Library)
		{
			MaterialIndex = Surfaces->FindMaterial(Health->GetBodyMaterial());
		}
		else
		{
			MaterialIndex = MaterialOf(Hit);
		}
		NoolithImpact Impact = {};
		noolith_bullet_hit_surface(Bullet, PointX, NormalX, Library, MaterialIndex, &Impact);
		if (Health)
		{
			const FNoolithUtf8 Bone(Health->BoneAt(Hit.ImpactPoint));
			NoolithHit BoneHit = {};
			if (noolith_bullet_make_hit(Bullet, &Impact, Bone.Str(), &BoneHit))
			{
				Health->ApplyHit(BoneHit);
			}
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
		return !noolith_bullet_done(Bullet);
	}
	return !noolith_bullet_done(Bullet);
}
